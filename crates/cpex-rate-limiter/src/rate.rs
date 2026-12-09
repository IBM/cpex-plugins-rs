use async_trait::async_trait;
use fred::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fmt::Write,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{sync::OnceCell, time::Instant};

#[derive(Debug)]
pub struct EvaluationError;
pub type Evaluation = Result<Decision, EvaluationError>;

pub struct Context<'a> {
    pub tenant: &'a str,
    pub user: &'a str,
    pub tool: &'a str,
    /// Caller Authorization value passed only to the two Guardrails plugins.
    pub caller_auth: Option<&'a str>,
    /// Allow-listed WXO tracing and identity context forwarded to Guardrails.
    pub context_headers: Option<&'a std::collections::HashMap<String, String>>,
    /// Full backend RPC response used only by Guardrails post-hooks.
    pub post_response: Option<&'a Value>,
}

#[derive(Debug, PartialEq)]
pub enum Decision {
    Allow,
    Modify(Value),
    Deny,
    ReplaceResult(String),
    Bypass,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct CounterKey(pub Vec<String>);
#[derive(Clone)]
pub struct Limit {
    pub key: CounterKey,
    pub max: u64,
    pub window: Duration,
}
#[async_trait]
pub trait RateCounter: Send + Sync {
    /// Atomically check and consume every applicable limit, or consume none.
    async fn consume(&self, limits: &[Limit]) -> Result<bool, EvaluationError>;
}
#[derive(Default)]
pub struct MemoryCounter {
    entries: Mutex<CounterState>,
}
#[derive(Default)]
struct CounterState {
    map: HashMap<CounterKey, (Instant, u64)>,
    last_cleanup: Option<Instant>,
}
#[async_trait]
impl RateCounter for MemoryCounter {
    async fn consume(&self, limits: &[Limit]) -> Result<bool, EvaluationError> {
        let now = Instant::now();
        let mut state = self.entries.lock().map_err(|_| EvaluationError)?;
        if state
            .last_cleanup
            .is_none_or(|last| now.duration_since(last) >= Duration::from_secs(1))
        {
            state.map.retain(|_, (until, _)| *until > now);
            state.last_cleanup = Some(now);
        }
        let map = &mut state.map;
        for l in limits {
            if map.get(&l.key).is_some_and(|(until, _)| *until <= now) {
                map.remove(&l.key);
            }
        }
        // Existing keys remain usable at capacity; do not silently evict active quotas.
        let missing = limits.iter().filter(|l| !map.contains_key(&l.key)).count();
        if map.len().saturating_add(missing) > 100_000 {
            return Err(EvaluationError);
        }
        if limits
            .iter()
            .any(|l| map.get(&l.key).is_some_and(|(_, n)| *n >= l.max))
        {
            return Ok(false);
        }
        for l in limits {
            let (_, n) = map.entry(l.key.clone()).or_insert((now + l.window, 0));
            *n += 1;
        }
        Ok(true)
    }
}

pub struct RedisRateCounter {
    client: Client,
    initialized: OnceCell<()>,
}

impl RedisRateCounter {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            initialized: OnceCell::new(),
        }
    }
}

fn redis_counter_key(parts: &[String]) -> Result<String, EvaluationError> {
    let [binding, scope, tenant, subject] = parts else {
        return Err(EvaluationError);
    };
    let digest = Sha256::digest(tenant.as_bytes());
    let mut tenant_hash = String::with_capacity(64);
    for byte in digest {
        write!(&mut tenant_hash, "{byte:02x}").map_err(|_| EvaluationError)?;
    }
    Ok(format!(
        "ng:rate:v1:{{{tenant_hash}}}:{binding}:{scope}:{subject}:60"
    ))
}

#[async_trait]
impl RateCounter for RedisRateCounter {
    async fn consume(&self, limits: &[Limit]) -> Result<bool, EvaluationError> {
        if limits.is_empty() {
            return Ok(true);
        }
        self.initialized
            .get_or_try_init(|| async {
                self.client.init().await.map_err(|_| EvaluationError)?;
                Ok(())
            })
            .await?;
        let mut keys = Vec::with_capacity(limits.len());
        let mut args = Vec::with_capacity(limits.len() + 1);
        for limit in limits {
            if limit.window != Duration::from_secs(60) || limit.max == 0 {
                return Err(EvaluationError);
            }
            keys.push(redis_counter_key(&limit.key.0)?);
            args.push(limit.max.to_string());
        }
        // Context Forge anchors fixed windows at the first accepted request.
        // Check all limits before incrementing so a denied request consumes none.
        args.push("60".to_string());
        let script = r#"
            for i, key in ipairs(KEYS) do
                local current = tonumber(redis.call('GET', key) or '0')
                if current >= tonumber(ARGV[i]) then return 0 end
            end
            local ttl = tonumber(ARGV[#KEYS + 1])
            for _, key in ipairs(KEYS) do
                local current = redis.call('INCR', key)
                if current == 1 then redis.call('EXPIRE', key, ttl) end
            end
            return 1
        "#;
        let allowed: i64 = self
            .client
            .eval(script, keys, args)
            .await
            .map_err(|_| EvaluationError)?;
        Ok(allowed == 1)
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RateConfig {
    #[serde(default)]
    per_user: Option<u64>,
    #[serde(default)]
    per_tenant: Option<u64>,
    #[serde(default)]
    per_tool: Option<u64>,
    window_secs: u64,
}

pub struct RateLimiter {
    config: RateConfig,
    counter: Arc<dyn RateCounter>,
    id: String,
    fail_open: bool,
}
impl RateLimiter {
    pub fn new(
        v: &Value,
        counter: Arc<dyn RateCounter>,
        id: String,
        fail_open: bool,
    ) -> Result<Self, String> {
        let c: RateConfig = serde_json::from_value(v.clone()).map_err(|_| "invalid rate config")?;
        if c.window_secs == 0
            || c.window_secs > 86400
            || [c.per_user, c.per_tenant, c.per_tool]
                .iter()
                .all(Option::is_none)
            || [c.per_user, c.per_tenant, c.per_tool].contains(&Some(0))
        {
            return Err("invalid rate limits".into());
        }
        Ok(Self {
            config: c,
            counter,
            id,
            fail_open,
        })
    }
    pub async fn evaluate(&self, ctx: &Context<'_>) -> Evaluation {
        if self.config.per_user.is_some() && ctx.user.is_empty() {
            return Err(EvaluationError);
        }
        let mut limits = Vec::new();
        for (scope, max, subject) in [
            ("tenant", self.config.per_tenant, ""),
            ("user", self.config.per_user, ctx.user),
            ("tool", self.config.per_tool, ctx.tool),
        ] {
            if let Some(max) = max {
                limits.push(Limit {
                    key: CounterKey(vec![
                        self.id.clone(),
                        scope.into(),
                        ctx.tenant.into(),
                        subject.into(),
                    ]),
                    max,
                    window: Duration::from_secs(self.config.window_secs),
                });
            }
        }
        match self.counter.consume(&limits).await {
            Ok(true) => Ok(Decision::Allow),
            Ok(false) => Ok(Decision::Deny),
            Err(_) if self.fail_open => Ok(Decision::Bypass),
            Err(error) => Err(error),
        }
    }
}
