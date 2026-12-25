//! Whether items fit: a stack per started pile, so what is promised always fits.

/// The free slots needed for `items`, each with how many of it one slot holds.
#[must_use]
pub fn slots_needed(items: &[(u32, u32)]) -> u32 {
    items.iter().map(|(count, most)| count.div_ceil((*most).max(1))).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_started_pile_needs_a_slot() {
        assert_eq!(slots_needed(&[]), 0);
        assert_eq!(slots_needed(&[(8, 64), (2, 64)]), 2);
        assert_eq!(slots_needed(&[(65, 64), (3, 1)]), 5);
    }
}
