use std::{sync::Arc, time::Duration};

use cpex_rate_limiter::rate::{CounterKey, Limit, MemoryCounter, RateCounter, RedisRateCounter};
use fred::prelude::*;
use sha2::{Digest, Sha256};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rate_concurrent_consumption_is_atomic() {
    let counter = Arc::new(MemoryCounter::default());
    let mut tasks = Vec::new();
    for _ in 0..100 {
        let counter = counter.clone();
        tasks.push(tokio::spawn(async move {
            counter
                .consume(&[Limit {
                    key: CounterKey(vec!["t".into()]),
                    max: 10,
                    window: Duration::from_secs(60),
                }])
                .await
                .unwrap()
        }));
    }
    let mut allowed = 0;
    for t in tasks {
        if t.await.unwrap() {
            allowed += 1;
        }
    }
    assert_eq!(allowed, 10);
}

#[tokio::test]
async fn rate_denial_does_not_partially_consume_another_limit() {
    let counter = MemoryCounter::default();
    let exhausted = Limit {
        key: CounterKey(vec!["exhausted".into()]),
        max: 1,
        window: Duration::from_secs(60),
    };
    let available = Limit {
        key: CounterKey(vec!["available".into()]),
        max: 1,
        window: Duration::from_secs(60),
    };
    assert!(
        counter
            .consume(std::slice::from_ref(&exhausted))
            .await
            .unwrap()
    );
    assert!(
        !counter
            .consume(&[exhausted, available.clone()])
            .await
            .unwrap()
    );
    assert!(counter.consume(&[available]).await.unwrap());
}

#[tokio::test]
async fn redis_counter_is_shared_between_instances() {
    let Ok(url) = std::env::var("POLICY_REDIS_TEST_URL") else {
        return;
    };
    let config = fred::types::config::Config::from_url(&url).unwrap();
    let client = Builder::from_config(config).build().unwrap();
    client.init().await.unwrap();
    let tenant = "rate-limit-test";
    let binding = format!("binding-test-{}", std::process::id());
    let limit = Limit {
        key: CounterKey(vec![
            binding.clone(),
            "tenant".into(),
            tenant.into(),
            String::new(),
        ]),
        max: 1,
        window: Duration::from_secs(60),
    };
    // Inspect the persisted entry to verify the Redis expiry as well as sharing.
    let tenant_hash = Sha256::digest(tenant.as_bytes());
    let key = format!("ng:rate:v1:{{{tenant_hash:x}}}:{binding}:tenant::60");
    let _: i64 = client.del(&key).await.unwrap();
    let first = RedisRateCounter::new(client.clone());
    let second = RedisRateCounter::new(client.clone());
    assert!(first.consume(std::slice::from_ref(&limit)).await.unwrap());
    let ttl: i64 = client.ttl(&key).await.unwrap();
    assert!((1..=60).contains(&ttl));
    assert!(!second.consume(std::slice::from_ref(&limit)).await.unwrap());
    let _: i64 = client.del(&key).await.unwrap();
}
