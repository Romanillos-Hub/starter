common::prefixed_id! {
    /// Chosen by the client (a UUID, v7 recommended), so uploading can
    /// answer `201` + `Location` without the command returning anything, and a
    /// retried request cannot create a second file.
    pub struct FileId("file");
}
