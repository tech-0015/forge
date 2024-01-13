//! Newtyped identifiers.
//!
//! Actions, targets and workers are all counted from one, and a build passes
//! all three around together. Wrapping them stops an action number being read
//! as a worker number at a call site where both are in scope.

use std::fmt;

macro_rules! counted_id {
    ($name:ident, $prefix:literal, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
        pub struct $name(u32);

        impl $name {
            /// The identifier numbered `raw`.
            #[must_use]
            pub const fn new(raw: u32) -> Self {
                Self(raw)
            }

            /// The number this identifier wraps.
            #[must_use]
            pub const fn get(self) -> u32 {
                self.0
            }

            /// The next identifier, or nothing at the end of the space.
            #[must_use]
            pub const fn next(self) -> Option<Self> {
                match self.0.checked_add(1) {
                    Some(raw) => Some(Self(raw)),
                    None => None,
                }
            }

            /// Use as a slice index.
            #[must_use]
            pub const fn index(self) -> usize {
                self.0 as usize
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}{}", $prefix, self.0)
            }
        }

        impl From<u32> for $name {
            fn from(raw: u32) -> Self {
                Self(raw)
            }
        }
    };
}

counted_id!(ActionId, "action:", "Names one action in a build graph.");
counted_id!(TargetId, "target:", "Names one declared target in a plan.");
counted_id!(WorkerId, "worker:", "Names one execution worker.");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_render_with_their_prefix() {
        assert_eq!(ActionId::new(7).to_string(), "action:7");
        assert_eq!(TargetId::new(7).to_string(), "target:7");
        assert_eq!(WorkerId::new(7).to_string(), "worker:7");
    }

    #[test]
    fn identifiers_round_trip_through_their_number() {
        assert_eq!(ActionId::new(42).get(), 42);
        assert_eq!(ActionId::from(42).index(), 42);
    }

    #[test]
    fn succession_stops_at_the_end_of_the_space() {
        assert_eq!(ActionId::new(1).next(), Some(ActionId::new(2)));
        assert_eq!(ActionId::new(u32::MAX).next(), None);
    }

    #[test]
    fn identifiers_order_by_number() {
        let mut ids = vec![ActionId::new(3), ActionId::new(1), ActionId::new(2)];
        ids.sort_unstable();
        assert_eq!(
            ids,
            vec![ActionId::new(1), ActionId::new(2), ActionId::new(3)]
        );
    }
}
