//! Fingers (and the mouse) on the screens a MUGEN screenpack draws itself:
//! title menu, character select, options, versus and storyboards. Those are
//! driven by buttons only, so a gesture becomes button presses.

use rugen_render::Camera;
use rugen_sim::Buttons;

/// The camera of a screenpack screen in `localcoord` on a `w`x`h` surface.
pub(crate) fn menu_camera(localcoord: [f32; 2], w: f32, h: f32) -> Camera {
    let sw = localcoord[1] * (w / h.max(1.0));
    Camera {
        screen: [sw, localcoord[1]],
        center: [0.0, localcoord[1] / 2.0],
        zoom: (sw / localcoord[0]).min(1.0),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Gesture {
    /// Finger lifted where it went down (window pixels).
    Tap(f32, f32),
    /// Finger dragged: the direction button and how many presses it is worth.
    Swipe(Buttons, usize),
}

/// What a finger that went down at `from` and lifted at `to` meant, on a
/// surface `height` pixels tall.
pub(crate) fn gesture(from: (f32, f32), to: (f32, f32), height: f32) -> Gesture {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let slop = height * 0.04;
    if dx.abs() < slop && dy.abs() < slop {
        return Gesture::Tap(to.0, to.1);
    }
    let mut b = Buttons::default();
    let dist = if dx.abs() > dy.abs() {
        // a finger to the left brings the next entry, as a list would
        if dx < 0.0 {
            b.r = true
        } else {
            b.l = true
        }
        dx.abs()
    } else {
        if dy < 0.0 {
            b.d = true
        } else {
            b.u = true
        }
        dy.abs()
    };
    let step = height * 0.12;
    Gesture::Swipe(b, ((dist / step.max(1.0)) as usize).clamp(1, 12))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_still_finger_taps_and_a_dragged_one_presses_a_direction() {
        assert_eq!(
            gesture((100.0, 100.0), (104.0, 97.0), 720.0),
            Gesture::Tap(104.0, 97.0)
        );
        let Gesture::Swipe(b, n) = gesture((100.0, 600.0), (110.0, 400.0), 720.0) else {
            panic!("a drag is not a tap");
        };
        assert!(b.d && !b.u && !b.l && !b.r);
        assert_eq!(n, 2);
        let Gesture::Swipe(b, n) = gesture((100.0, 100.0), (150.0, 100.0), 720.0) else {
            panic!("a drag is not a tap");
        };
        assert!(b.l);
        assert_eq!(n, 1);
    }
}
