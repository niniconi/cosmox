/// Slot ids implemented by the Flutter library view page.
pub const LIBRARY_VIEW_HEADER: &str = "library.view.header";
pub const LIBRARY_VIEW_TOOLBAR: &str = "library.view.toolbar";
pub const LIBRARY_VIEW_CONTENT: &str = "library.view.content";
pub const LIBRARY_VIEW_FOOTER: &str = "library.view.footer";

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

pub fn library_view_slot_ids() -> impl Iterator<Item = &'static str> {
    LIBRARY_VIEW_SLOTS.iter().map(|slot| slot.id)
}
