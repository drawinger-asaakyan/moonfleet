/// Случайное число: по нему различают игры и кампании.
pub fn random() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let seed = std::collections::hash_map::RandomState::new();
    seed.build_hasher().finish()
}
