//! A Window Server rectangle does not establish which window would receive
//! an event. For structured AX evidence and read-only labels only, require
//! the focused window, AppKit mouse routing and the system AX hit to agree.
//! This does not establish visual transparency or allow pixel-only proof.
use super::{Bounds, Result, Snapshot};

fn anchors(region: Bounds, mut hit: impl FnMut(f64, f64) -> Result<()>) -> Result<()> {
    if region.width < 2. || region.height < 2. {
        return Err("unknown_bounds");
    }
    for dx in [0.5, region.width / 2., region.width - 0.5] {
        for dy in [0.5, region.height / 2., region.height - 0.5] {
            hit(region.x + dx, region.y + dy)?;
        }
    }
    Ok(())
}

fn belongs_to_region(owner: usize, hit: usize, parents: &[Option<usize>]) -> bool {
    owner < parents.len() && (owner == hit || parents.get(hit).copied().flatten() == Some(owner))
}

impl Snapshot {
    /// Any overlap, inaccessible point or foreign hit is a veto.
    /// Only use this with a complete object inventory or an AX state read.
    pub(super) fn routed_region(&self, owner: usize) -> Result<()> {
        let region = self.nodes[owner].bounds.ok_or("missing_bounds")?;
        self.window.uncovered(region)?;
        self.front()?;
        anchors(region, |x, y| {
            let local = self.app.hit(x, y)?;
            let hit = self
                .elements
                .iter()
                .position(|e| *e == local)
                .ok_or("unknown_hit")?;
            if !belongs_to_region(owner, hit, &self.parents) {
                return Err("unknown_hit");
            }
            self.verify_element(&local)?;
            local.system_hit(x, y)?;
            super::events::check_mouse_window(self.window.window_id, x, y)
        })?;
        self.front()
    }

    /// Recheck the actual point independently of the sampled region.
    pub(super) fn routed_target(&self, index: usize, x: f64, y: f64) -> Result<()> {
        self.front()?;
        let expected = &self.elements[index];
        self.verify_element(expected)?;
        if self.app.hit(x, y)? != *expected {
            return Err("unexpected_hit");
        }
        expected.system_hit(x, y)?;
        super::events::check_mouse_window(self.window.window_id, x, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a19_a20_a_sibling_or_popup_inside_the_same_window_is_not_the_approved_surface() {
        let parents = [None, Some(0), Some(1), Some(0), Some(2)];
        assert!(belongs_to_region(1, 1, &parents));
        assert!(belongs_to_region(1, 2, &parents));
        for hit in [0, 3, 4, 5] {
            assert!(!belongs_to_region(1, hit, &parents));
        }
        assert!(!belongs_to_region(5, 5, &parents));
    }

    #[test]
    fn a18_a20_only_complete_mouse_and_ax_coverage_can_pass() {
        let region = Bounds {
            x: -120.,
            y: 10.,
            width: 96.,
            height: 50.,
        };
        let mut points = Vec::new();
        anchors(region, |x, y| {
            points.push((x, y));
            Ok(())
        })
        .unwrap();
        assert_eq!(points.len(), 9);
        assert_eq!(points[0], (-119.5, 10.5));
        assert_eq!(points[4], (-72., 35.));
        assert_eq!(points[8], (-24.5, 59.5));
        for blocked in points {
            assert!(
                anchors(region, |x, y| if (x, y) == blocked {
                    Err("covered")
                } else {
                    Ok(())
                })
                .is_err()
            );
        }
        assert!(anchors(Bounds::default(), |_, _| Ok(())).is_err());
    }
}
