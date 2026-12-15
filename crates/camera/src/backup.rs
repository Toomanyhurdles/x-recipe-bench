//! The camera's whole-settings backup: one object the camera offers in
//! USB RAW CONV./BACKUP RESTORE mode (object handle 0), which Fujifilm's
//! own backup tool downloads and uploads.
//!
//! The procedure is the PTP standard's object transfer (ISO 15740):
//! GetObjectInfo + GetObject to download, SendObjectInfo + SendObject to
//! restore. The camera turns down a download and a restore in the same
//! session, so callers reconnect between the two (the camera worker does).
//!
//! The backup holds the camera's serial number in plain text, so files
//! made from it are private and must not be shared.
//!
//! Facts used here (handle 0, the dataset length, object format 0x5000,
//! the model name at 0x14) were learnt from studying grawji
//! (github.com/p5k369/grawji), which measured them on real cameras. The
//! code is this project's own.

use crate::camera::Camera;
use crate::error::{Error, Result};
use crate::ptp::{self, op, LONG};
use crate::transport::Transport;

/// The object handle of the settings backup.
const BACKUP_HANDLE: u32 = 0;
/// Standard PTP SendObjectInfo / SendObject (the backup uses these, not
/// the Fujifilm variants the RAF upload uses).
const SEND_OBJECT_INFO: u16 = 0x100C;
const SEND_OBJECT: u16 = 0x100D;
/// The object format Fujifilm's tool declares for the backup.
const BACKUP_FORMAT: u16 = 0x5000;
/// Length of the ObjectInfo dataset Fujifilm's tool sends.
const OBJECT_INFO_LEN: usize = 1076;
/// Every backup starts with this.
const MAGIC: &[u8] = b"FUJIFILM";
/// Where the camera's model name sits (ASCII, zero-terminated), and where
/// the serial number starts after it.
const MODEL_AT: usize = 0x14;
const SERIAL_AT: usize = 0x34;

/// The model a backup was made on, or `None` if it is not a backup.
pub fn model_of(blob: &[u8]) -> Option<String> {
    if !blob.starts_with(MAGIC) || blob.len() < SERIAL_AT {
        return None;
    }
    let raw = &blob[MODEL_AT..SERIAL_AT];
    let end = raw.iter().position(|b| *b == 0).unwrap_or(raw.len());
    let model = String::from_utf8_lossy(&raw[..end]).trim().to_string();
    (!model.is_empty()).then_some(model)
}

impl<T: Transport> Camera<T> {
    /// Downloads the camera's settings backup. Changes nothing on the camera.
    pub fn read_backup(&mut self) -> Result<Vec<u8>> {
        self.require_conversion_mode()?;
        self.ptp.ask(op::GET_OBJECT_INFO, &[BACKUP_HANDLE])?.require("describe its settings backup")?;
        let blob = self.ptp.run(op::GET_OBJECT, &[BACKUP_HANDLE], None, LONG)?.require("send its settings backup")?;
        if model_of(&blob).is_none() {
            return Err(Error::Other("The camera sent something that is not a settings backup.".into()));
        }
        Ok(blob)
    }

    /// Uploads a settings backup. This changes the camera's settings for
    /// good, so callers check first that it was made on this model and has
    /// the same size as the camera's own (see [`check_restore`]).
    pub fn restore_backup(&mut self, blob: &[u8]) -> Result<()> {
        self.require_conversion_mode()?;
        let mut info = vec![0u8; OBJECT_INFO_LEN];
        info[4..6].copy_from_slice(&BACKUP_FORMAT.to_le_bytes());
        info[8..12].copy_from_slice(&(blob.len() as u32).to_le_bytes());
        self.ptp.run(SEND_OBJECT_INFO, &[0, 0], Some(&info), ptp::SHORT)?.require("accept the settings description")?;
        self.ptp.run(SEND_OBJECT, &[], Some(blob), LONG)?.require("accept the settings backup")?;
        Ok(())
    }
}

/// Why `blob` may not be restored onto a camera whose own backup is
/// `current`, or `None` if it may.
pub fn check_restore(blob: &[u8], current: &[u8]) -> Option<String> {
    let Some(want) = model_of(blob) else {
        return Some("That file is not a Fujifilm settings backup.".into());
    };
    let have = model_of(current).unwrap_or_else(|| "unknown".into());
    if want != have {
        return Some(format!("That backup is from an {want}; the camera is an {have}."));
    }
    if blob.len() != current.len() {
        return Some(format!(
            "That backup is {} bytes but this camera's are {} bytes (a different firmware, perhaps), so it was not restored.",
            blob.len(),
            current.len()
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blob(model: &str, len: usize) -> Vec<u8> {
        let mut b = vec![0u8; len];
        b[..8].copy_from_slice(MAGIC);
        b[MODEL_AT..MODEL_AT + model.len()].copy_from_slice(model.as_bytes());
        b
    }

    #[test]
    fn the_model_is_read_from_the_header() {
        assert_eq!(model_of(&blob("X100F", 5660)).as_deref(), Some("X100F"));
        assert_eq!(model_of(b"not a backup at all, really not one"), None);
    }

    #[test]
    fn only_a_backup_of_the_same_body_and_size_may_be_restored() {
        let own = blob("X-T3", 33404);
        assert_eq!(check_restore(&blob("X-T3", 33404), &own), None);
        assert!(check_restore(&blob("X-T30", 33404), &own).unwrap().contains("X-T30"));
        assert!(check_restore(&blob("X-T3", 100), &own).unwrap().contains("bytes"));
        assert!(check_restore(b"nonsense", &own).is_some());
    }
}
