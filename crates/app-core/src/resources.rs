use std::num::NonZeroU64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resource {
    Desktop,
    SteamVr,
    Images,
}

#[derive(Clone, Copy)]
pub struct MemoryPolicy {
    pub limit_bytes: Option<NonZeroU64>,
    order: [Resource; 3],
}

impl Default for MemoryPolicy {
    fn default() -> Self {
        Self {
            limit_bytes: NonZeroU64::new(150_000_000),
            order: [Resource::Desktop, Resource::SteamVr, Resource::Images],
        }
    }
}

impl MemoryPolicy {
    pub fn release_order(&self) -> [Resource; 3] {
        self.order
    }

    pub fn set_order(&mut self, order: [Resource; 3]) -> bool {
        if order[0] == order[1] || order[0] == order[2] || order[1] == order[2] {
            return false;
        }
        self.order = order;
        true
    }

    /// The release callback returns false for inactive resources.
    /// The caller controls when resources can be created again.
    pub fn enforce(
        &self,
        mut measure: impl FnMut() -> std::io::Result<u64>,
        mut release: impl FnMut(Resource) -> bool,
    ) -> std::io::Result<()> {
        let Some(limit) = self.limit_bytes else {
            return Ok(());
        };
        let mut bytes = measure()?;
        for resource in self.order {
            if bytes < limit.get() {
                break;
            }
            if release(resource) {
                bytes = measure()?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DisplayMode {
    #[default]
    Automatic,
    Both,
    Desktop,
    SteamVr,
}

impl DisplayMode {
    /// Use a debounced readiness signal that includes overlay initialization.
    pub fn displays(self, vr_ready: bool) -> (bool, bool) {
        match self {
            Self::Automatic => (!vr_ready, vr_ready),
            Self::Both => (true, vr_ready),
            Self::Desktop => (true, false),
            Self::SteamVr => (false, vr_ready),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_releases_in_order_and_stops_below_the_limit() {
        let mut policy = MemoryPolicy::default();
        let mut readings = [150_000_000, 149_999_999].into_iter();
        let mut released = Vec::new();
        policy
            .enforce(
                || Ok(readings.next().unwrap()),
                |resource| {
                    released.push(resource);
                    resource != Resource::Desktop
                },
            )
            .unwrap();
        assert_eq!(released, [Resource::Desktop, Resource::SteamVr]);

        assert!(policy.set_order([Resource::Images, Resource::Desktop, Resource::SteamVr]));
        policy.limit_bytes = NonZeroU64::new(100);
        let mut readings = [100, 99].into_iter();
        let mut released = Vec::new();
        policy
            .enforce(
                || Ok(readings.next().unwrap()),
                |resource| {
                    released.push(resource);
                    true
                },
            )
            .unwrap();
        assert_eq!(released, [Resource::Images]);
        policy.limit_bytes = None;
        policy
            .enforce(|| panic!("disabled"), |_| panic!("disabled"))
            .unwrap();
    }

    #[test]
    fn display_modes_follow_vr_readiness() {
        use DisplayMode::*;
        for (mode, unavailable, available) in [
            (Automatic, (true, false), (false, true)),
            (Both, (true, false), (true, true)),
            (Desktop, (true, false), (true, false)),
            (SteamVr, (false, false), (false, true)),
        ] {
            assert_eq!(mode.displays(false), unavailable);
            assert_eq!(mode.displays(true), available);
        }
    }
}
