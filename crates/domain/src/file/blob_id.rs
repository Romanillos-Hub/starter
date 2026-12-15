common::prefixed_id! {
    /// The stored object that holds one version of a file's bytes. A new one
    /// for every upload, so replacing never overwrites bytes that the database
    /// still points at.
    pub struct BlobId("blob");
}
