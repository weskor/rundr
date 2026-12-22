//! The poses of this feature (`rundr_kernel::poses`): a scene and the input that brings it to a state under the pointer or the keyboard, named `scene@label`. Declared beside the scenes
//! of the feature; a new hover-revealed or focusable piece gets one.

use rundr_kernel::poses::{Pose, Step::*};

pub const POSES: &[Pose] = &[
    // The head: the close button, and the switch between two agents.
    Pose::new("agent-form", "close-hover", &[Hover("agent-close")]),
    Pose::new("agent-form", "close-focus", &[Region("side"), Focus("agent-close")]),
    Pose::new("agent-two", "switch-hover", &[Hover("agent-switch-t2")]),
    Pose::new("agent-two", "switch-focus", &[Region("side"), Focus("agent-switch-t2")]),
    // A Pick's option, an Input and each Button: hovered, and reached by the keyboard with the ring.
    Pose::new("agent-form", "pick-hover", &[Hover("agent-which-1")]),
    Pose::new("agent-form", "pick-focus", &[Region("side"), Focus("agent-which-1")]),
    Pose::new("agent-form", "input-focus", &[Region("side"), Focus("input")]),
    Pose::new("agent-form", "primary-hover", &[Hover("agent-go")]),
    Pose::new("agent-form", "primary-focus", &[Region("side"), Focus("agent-go")]),
    Pose::new("agent-form", "default-hover", &[Hover("agent-stop")]),
    Pose::new("agent-form", "default-focus", &[Region("side"), Focus("agent-stop")]),
    Pose::new("agent-buttons", "danger-hover", &[Hover("agent-a")]),
    Pose::new("agent-buttons", "danger-focus", &[Region("side"), Focus("agent-a")]),
    Pose::new("agent-multiple", "check-focus", &[Region("side"), Focus("agent-which-0")]),
    Pose::new("agent-form", "pick-arrows", &[Region("side"), Focus("agent-which-1"), Key("Down"), Expect("agent-which-2")]),
    Pose::new("agent-multiple", "send-hover", &[Hover("agent-send")]),
    Pose::new("agent-multiple", "send-focus", &[Region("side"), Focus("agent-send")]),
    // A diagram in the panel's Markdown: its tools show under the pointer and are reached by the keyboard.
    Pose::new("agent-diagram", "card-hover", &[Hover("diagram-agent-text-0-drawing")]),
    Pose::new("agent-diagram", "tool-hover", &[Hover("diagram-agent-text-0-zoom-in")]),
    Pose::new("agent-diagram", "tools-focus", &[Region("side"), Tap("diagram-agent-text-0-drawing"), Key("shift+Tab"), Expect("diagram-agent-text-0-zoom-out")]),
    // The tab's dot, with the pointer on the tab.
    // The region closed with something unread: the dot is on the titlebar's button, and pressing it again opens the Agent panel.
    Pose::new("agent-unread", "closed", &[Tap("titlebar-side")]),
    Pose::new("agent-unread", "opened-on-it", &[Tap("titlebar-side"), Wait(400), Tap("titlebar-side")]),
    Pose::new("agent-unread", "tab-hover", &[Hover("side-tab-agent")]),
];
