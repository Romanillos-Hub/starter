common::prefixed_id! {
    /// Chosen by the client (a UUID, v7 recommended), so writing a note can
    /// answer `201` + `Location` without the command returning anything, and a
    /// retried request cannot create a second note.
    pub struct NoteId("note");
}
