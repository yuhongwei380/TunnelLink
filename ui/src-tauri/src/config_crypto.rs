//! Only build-scoped section keys are included. The master stays on the build host.
//! This protects against plaintext extraction, not a debugger on an authorized device.
use base64::{engine::general_purpose::STANDARD, Engine};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use serde::Deserialize;

const INVALID: &str = "Built-in configuration authentication failed.";
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Archive<'a> {
    v: u8,
    salt: &'a str,
    #[serde(borrow)]
    parts: Vec<&'a str>,
}
impl Archive<'_> {
    fn open(&self, keys: &[u8], name: &str) -> Result<String, &'static str> {
        let index = match name {
            "builtin" => 0,
            "routing" => 1,
            "demo" => 2,
            _ => return Err(INVALID),
        };
        let count = self.parts.len();
        if self.v != 1 || !(2..=3).contains(&count) || keys.len() != 32 * count || index >= count {
            return Err(INVALID);
        }
        let mut data = STANDARD.decode(self.parts[index]).map_err(|_| INVALID)?;
        if data.len() < 12 + AES_256_GCM.tag_len() {
            return Err(INVALID);
        }
        let key = LessSafeKey::new(
            UnboundKey::new(&AES_256_GCM, &keys[index * 32..(index + 1) * 32])
                .map_err(|_| INVALID)?,
        );
        let aad = format!("TunnelLink/v1/{name}/{count}/{}", self.salt);
        let (iv, body) = data.split_at_mut(12);
        let nonce = Nonce::try_assume_unique_for_key(iv).map_err(|_| INVALID)?;
        let len = key
            .open_in_place(nonce, Aad::from(aad.as_bytes()), body)
            .map_err(|_| INVALID)?
            .len();
        data.copy_within(12..12 + len, 0);
        data.truncate(len);
        String::from_utf8(data).map_err(|_| INVALID)
    }
}

#[cfg(tl_builtin)]
pub fn decrypt(name: &str) -> Result<String, &'static str> {
    static ARCHIVE: std::sync::LazyLock<Result<Archive<'static>, ()>> =
        std::sync::LazyLock::new(|| {
            serde_json::from_str(include_str!("../../../resources/settings/builtin.enc"))
                .map_err(|_| ())
        });
    ARCHIVE.as_ref().map_err(|_| INVALID)?.open(
        include_bytes!("../../../resources/settings/builtin.keys"),
        name,
    )
}

#[test]
fn node_archive_authenticates_each_section() {
    let mut archive:Archive=serde_json::from_str(r#"{"v":1,"salt":"lYKntAuTwJYxTUUSpoVp489GbW/R+0/7ZRq4zKKdXxE=","parts":["yIz2K2ff34WACsIF8P5l1cRpCiFCh+krZcV8cKmSyY8MEOha/sNEeMPowQ==","lnZ0BmqM9Yx2pUEa2JyIP0qRYUATm9uyMrqtSNIFPFuIjLrzgmJaNKVS0G1KLWC4cSSY","FwPB2bCTjJM2Kx241yzHFAIJUXcwV2RuGfFZ4aHBaWSC/qip83fVng=="]}"#).unwrap();
    let mut keys=STANDARD.decode("AAwEFABbMdoE3FdcoXeVT8bVHaBGzDa4sIdrDAS40m9d5ayq8XuuRHTa6FqxumGWgScoclCNEy2OpaATDH2M4sawIHz4Nyhm4cQzvZ0auA6zm+ep1DjS7fE4s+yBtxaM").unwrap();
    assert_eq!(archive.open(&keys, "builtin").unwrap(), "example-profile");
    assert_eq!(archive.open(&keys, "demo").unwrap(), "example-demo");
    assert_eq!(
        archive.open(&keys, "routing").unwrap(),
        r#"{"edition":"developer"}"#
    );
    keys[0] ^= 1;
    assert!(archive.open(&keys, "builtin").is_err());
    keys[0] ^= 1;
    archive.parts.swap(0, 2);
    assert!(archive.open(&keys, "builtin").is_err());
    archive.parts.swap(0, 2);
    archive.parts.pop();
    assert!(archive.open(&keys[..64], "routing").is_err());
}
