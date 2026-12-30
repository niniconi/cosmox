/// Slot ids implemented by the Flutter library view page.
pub const LIBRARY_VIEW_HEADER: &str = "library.view.header";
pub const LIBRARY_VIEW_TOOLBAR: &str = "library.view.toolbar";
pub const LIBRARY_VIEW_CONTENT: &str = "library.view.content";
pub const LIBRARY_VIEW_FOOTER: &str = "library.view.footer";

/// Slot ids implemented by the Flutter resource detail page.
pub const RESOURCE_DETAIL_HEADER: &str = "resource.detail.header";
pub const RESOURCE_DETAIL_CONTENT: &str = "resource.detail.content";

/// A host slot definition. The server exposes slot metadata to plugins and
/// clients; the client owns the actual widget mount point and context object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotDefinition {
    pub id: &'static str,
    pub context: &'static [&'static str],
    pub allow_content_replace: bool,
}

pub const LIBRARY_VIEW_SLOTS: &[SlotDefinition] = &[
    SlotDefinition {
        id: LIBRARY_VIEW_HEADER,
        context: &["library", "labels"],
        allow_content_replace: false,
    },
    SlotDefinition {
        id: LIBRARY_VIEW_TOOLBAR,
        context: &["library", "pagination", "labels"],
        allow_content_replace: false,
    },
    SlotDefinition {
        id: LIBRARY_VIEW_CONTENT,
        context: &[
            "library",
            "resources",
            "all_resources",
            "pagination",
            "labels",
        ],
        allow_content_replace: true,
    },
    SlotDefinition {
        id: LIBRARY_VIEW_FOOTER,
        context: &["library", "labels"],
        allow_content_replace: false,
    },
];

pub const RESOURCE_DETAIL_SLOTS: &[SlotDefinition] = &[
    SlotDefinition {
        id: RESOURCE_DETAIL_HEADER,
        context: &["resource", "metadata", "labels", "layout"],
        allow_content_replace: false,
    },
    SlotDefinition {
        id: RESOURCE_DETAIL_CONTENT,
        context: &["resource", "metadata", "labels", "layout"],
        allow_content_replace: true,
    },
];

pub fn library_view_slot_ids() -> impl Iterator<Item = &'static str> {
    LIBRARY_VIEW_SLOTS.iter().map(|slot| slot.id)
}

pub fn resource_detail_slot_ids() -> impl Iterator<Item = &'static str> {
    RESOURCE_DETAIL_SLOTS.iter().map(|slot| slot.id)
}

pub fn all_slots() -> impl Iterator<Item = &'static SlotDefinition> {
    LIBRARY_VIEW_SLOTS.iter().chain(RESOURCE_DETAIL_SLOTS)
}
