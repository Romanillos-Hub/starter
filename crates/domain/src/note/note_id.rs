common::prefixed_id! {
    /// Chosen by the client (a UUID, v7 recommended), so a retried request
    /// cannot create a second note.
    pub struct NoteId("note");
}
