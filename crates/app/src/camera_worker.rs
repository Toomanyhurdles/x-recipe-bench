//! Background thread that owns the camera, so the window never freezes
//! while the camera is busy.

use crate::events::{AppEvent, EventSender, PreviewKey};
use crate::export::Finish;
use crate::orientation::Orientation;
use crate::state::CameraStatus;
use eframe::egui::ColorImage;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::time::Instant;
use xrp_camera::profile::Profile;
use xrp_camera::transport::{Transport, UsbTransport};
use xrp_camera::{busy, Camera, Error, RenderSize};
use crate::slots::{SlotInfo, SlotReport};
use xrp_camera::slots;
use xrp_recipes::{apply, library, slot, Recipe, Settings};

/// A real camera on USB, or the simulated one.
type AnyTransport = Box<dyn Transport + Send>;

/// Connects to the camera. With `XRP_SIMULATED_CAMERA` set, a simulated
/// X-T4 with seven custom slots is used instead, for trying the app's
/// camera screens without hardware (it cannot develop real pictures).
fn open_camera() -> Result<Camera<AnyTransport>, Error> {
    if std::env::var_os("XRP_SIMULATED_CAMERA").is_some() {
        return Camera::start(Box::new(xrp_camera::sim::FakeCamera::with_slots()) as AnyTransport);
    }
    Camera::start(Box::new(UsbTransport::open()?) as AnyTransport)
}

/// A recipe to develop with.
#[derive(Clone)]
pub struct RecipeJob {
    pub file_name: String,
    pub name: String,
    pub settings: Settings,
}

pub enum CameraCommand {
    Connect,
    Disconnect,
    /// Stop the desktop's camera service, then connect.
    FreeFromDesktopService,
    /// Connect when the app opens: like `Connect`, but if the desktop's
    /// automatic camera service (gvfs) holds the camera, free it at once
    /// rather than waiting for the "Free the camera and connect" button.
    ConnectAtStartup,
    /// Develop a reduced-size preview for one of the copies in the Preview
    /// panel (`slot`). `recipe: None` means the original look.
    Preview { slot: usize, raf: PathBuf, recipe: Option<RecipeJob> },
    /// Develop at full size and write the result to `dest`, finished as
    /// `finish` says (turned, resized, bordered).
    Export { raf: PathBuf, recipe: Option<RecipeJob>, dest: PathBuf, finish: Finish },
    /// Drop every export that has not started yet.
    CancelExports,
    /// Develop `raf` with a recipe at preview size and save it, small, as
    /// the recipe's sample picture. Done only when nothing else is waiting.
    Sample { raf: PathBuf, job: RecipeJob, dest: PathBuf, orientation: Orientation },
    /// Read every custom slot (C1, C2, …).
    ReadSlots,
    /// Store a recipe and a name in custom slot `number`. What the slot
    /// held is first saved as a recipe file in `backup_folder`.
    WriteSlot { number: u16, name: String, job: RecipeJob, backup_folder: PathBuf },
    /// Store a recipe on a film-simulation dial position (FS1 = 1), on
    /// bodies that have the dial (through the settings backup).
    WriteDial { position: u16, job: RecipeJob },
    /// Develop `raf` for one of the tools (contact sheet, sweep, search…)
    /// and send the picture back tagged `tag`.
    Render { tag: u64, raf: PathBuf, recipe: Option<RecipeJob>, full: bool },
    /// Save the camera's whole settings to `dest`.
    BackupSettings { dest: PathBuf },
    /// Put settings saved earlier back on the camera.
    RestoreSettings { source: PathBuf },
}

pub fn spawn(events: EventSender) -> Sender<CameraCommand> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("camera".into())
        .spawn(move || {
            Worker { events, camera: None, loaded: None, profile_changed: false }.run(rx)
        })
        .expect("could not start the camera thread");
    tx
}

/// The RAF currently held by the camera.
struct Loaded {
    raf: PathBuf,
    /// Its profile as first read: the settings it was shot with.
    as_shot: Profile,
}

struct Worker {
    events: EventSender,
    camera: Option<Camera<AnyTransport>>,
    loaded: Option<Loaded>,
    /// True once a recipe has been written, so "as shot" must be written back.
    profile_changed: bool,
}

/// Removes every preview request that a later request for the same copy
/// replaces. Returns what the removed requests were for.
fn drop_superseded_previews(queue: &mut std::collections::VecDeque<CameraCommand>) -> Vec<PreviewKey> {
    let mut newest: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for (index, command) in queue.iter().enumerate() {
        if let CameraCommand::Preview { slot, .. } = command {
            newest.insert(*slot, index);
        }
    }
    let mut skipped = Vec::new();
    let mut index = 0;
    queue.retain(|command| {
        let keep = match command {
            CameraCommand::Preview { slot, raf, recipe } => {
                let keep = newest.get(slot) == Some(&index);
                if !keep {
                    skipped.push(key(raf, recipe));
                }
                keep
            }
            _ => true,
        };
        index += 1;
        keep
    });
    // A request dropped in favour of an identical one is not really skipped.
    let kept: Vec<PreviewKey> = queue
        .iter()
        .filter_map(|c| match c {
            CameraCommand::Preview { raf, recipe, .. } => Some(key(raf, recipe)),
            _ => None,
        })
        .collect();
    skipped.retain(|k| !kept.contains(k));
    skipped
}

fn key(raf: &Path, recipe: &Option<RecipeJob>) -> PreviewKey {
    PreviewKey {
        raf: raf.to_path_buf(),
        recipe: recipe.as_ref().map(|r| r.file_name.clone()),
        variant: recipe.as_ref().map(|r| r.settings.fingerprint()).unwrap_or(0),
    }
}

impl Worker {
    fn run(mut self, rx: Receiver<CameraCommand>) {
        let mut queue: std::collections::VecDeque<CameraCommand> = std::collections::VecDeque::new();
        loop {
            if queue.is_empty() {
                match rx.recv() {
                    Ok(command) => queue.push_back(command),
                    Err(_) => break,
                }
            }
            while let Ok(command) = rx.try_recv() {
                queue.push_back(command);
            }
            // If previews have piled up for a copy, only its newest matters.
            for skipped in drop_superseded_previews(&mut queue) {
                self.events.send(AppEvent::PreviewSkipped(skipped));
            }
            // A cancel removes the exports waiting behind it.
            if queue.iter().any(|c| matches!(c, CameraCommand::CancelExports)) {
                let before = queue.len();
                queue.retain(|c| !matches!(c, CameraCommand::Export { .. } | CameraCommand::CancelExports));
                // One of the removed entries was the cancel itself.
                self.events.send(AppEvent::ExportsCancelled(before - queue.len() - 1));
            }
            // Sample pictures wait for everything else.
            let next = queue.iter().position(|c| !matches!(c, CameraCommand::Sample { .. })).unwrap_or(0);
            let Some(command) = queue.remove(next) else { continue };
            match command {
                CameraCommand::Connect => {
                    self.connect();
                }
                CameraCommand::ConnectAtStartup => {
                    if let CameraStatus::Busy { holder: Some(holder) } = self.connect() {
                        if busy::is_desktop_service(&holder) {
                            self.events.log("The desktop's camera service had the camera; freeing it.");
                            match busy::release_from_desktop_service() {
                                Ok(()) => self.events.log("Stopped the desktop camera service until next login."),
                                Err(e) => self.events.log(e),
                            }
                            std::thread::sleep(std::time::Duration::from_millis(800));
                            self.connect();
                        }
                    }
                }
                CameraCommand::Disconnect => self.disconnect(),
                CameraCommand::FreeFromDesktopService => {
                    match busy::release_from_desktop_service() {
                        Ok(()) => self.events.log("Stopped the desktop camera service until next login."),
                        Err(e) => self.events.log(e),
                    }
                    std::thread::sleep(std::time::Duration::from_millis(800));
                    self.connect();
                }
                CameraCommand::Preview { raf, recipe, .. } => {
                    let started = Instant::now();
                    let key = key(&raf, &recipe);
                    let result = self
                        .develop(&raf, recipe.as_ref(), RenderSize::Preview)
                        .and_then(|(bytes, notes)| Ok((decode(&bytes)?, notes)));
                    match result {
                        Ok((image, notes)) => self.events.send(AppEvent::Developed {
                            key,
                            image,
                            seconds: started.elapsed().as_secs_f32(),
                            notes,
                        }),
                        Err(e) => self.fail(key, e, false),
                    }
                }
                CameraCommand::Export { raf, recipe, dest, mut finish } => {
                    let started = Instant::now();
                    let key = key(&raf, &recipe);
                    if finish.options.describe {
                        finish.meta.recipe = recipe.as_ref().map(|j| j.name.clone());
                    }
                    let output = finish.options.format.camera_output();
                    let result = self.develop_as(&raf, recipe.as_ref(), RenderSize::Full, output).and_then(|(bytes, mut notes)| {
                        let (bytes, more) = finish.apply_noting(bytes)?;
                        notes.extend(more);
                        craft_atomic::atomic_write(&dest, &bytes)
                            .map_err(|e| Error::Other(format!("Could not save {}: {e}", dest.display())))?;
                        Ok(notes)
                    });
                    match result {
                        Ok(notes) => {
                            for note in notes {
                                self.events.log(format!("Note: {note}"));
                            }
                            self.events.send(AppEvent::Exported {
                                dest,
                                seconds: started.elapsed().as_secs_f32(),
                            })
                        }
                        Err(e) => self.fail(key, e, true),
                    }
                }
                CameraCommand::CancelExports => {}
                CameraCommand::Render { tag, raf, recipe, full } => {
                    let size = if full { RenderSize::Full } else { RenderSize::Preview };
                    let result = self
                        .develop(&raf, recipe.as_ref(), size)
                        .and_then(|(bytes, _)| decode_rgb(&bytes));
                    if let Err(error) = &result {
                        self.drop_if_lost(error);
                    }
                    self.events.send(AppEvent::Rendered { tag, result: result.map_err(|e| e.to_string()) });
                }
                CameraCommand::BackupSettings { dest } => {
                    let result = self.backup_settings(&dest);
                    if let Err(error) = &result {
                        self.drop_if_lost(error);
                    }
                    self.events.log(match result {
                        Ok(model) => format!(
                            "Saved the {model}'s settings to {}. The file holds the camera's serial number: keep it private.",
                            dest.display()
                        ),
                        Err(e) => format!("Could not save the camera's settings: {e}"),
                    });
                }
                CameraCommand::RestoreSettings { source } => {
                    let result = self.restore_settings(&source);
                    if let Err(error) = &result {
                        self.drop_if_lost(error);
                    }
                    self.events.log(match result {
                        Ok(()) => format!("Put the settings from {} back on the camera.", source.display()),
                        Err(e) => format!("Could not restore the camera's settings: {e}"),
                    });
                }
                CameraCommand::WriteDial { position, job } => {
                    let result = self.write_dial(position, &job);
                    if let Err(error) = &result {
                        self.drop_if_lost(error);
                    }
                    self.events.send(AppEvent::SlotWritten(result.map_err(|e| e.to_string())));
                }
                CameraCommand::Sample { raf, job, dest, orientation } => {
                    let result = self.develop(&raf, Some(&job), RenderSize::Preview).and_then(|(bytes, _notes)| {
                        save_sample(&bytes, orientation, &dest)
                    });
                    if let Err(error) = &result {
                        self.drop_if_lost(error);
                    }
                    self.events.send(AppEvent::SampleMade {
                        recipe_file: job.file_name,
                        result: result.map_err(|e| e.to_string()),
                    });
                }
                CameraCommand::ReadSlots => {
                    let result = self.read_slots();
                    if let Err(error) = &result {
                        self.drop_if_lost(error);
                    }
                    self.events.send(AppEvent::Slots(result.map_err(|e| e.to_string())));
                }
                CameraCommand::WriteSlot { number, name, job, backup_folder } => {
                    let result = self.upload_to_slot(number, &name, &job, &backup_folder);
                    if let Err(error) = &result {
                        self.drop_if_lost(error);
                    }
                    // Show the slots as they are now, whatever happened.
                    if self.camera.is_some() {
                        if let Ok(slots) = self.read_slots() {
                            self.events.send(AppEvent::Slots(Ok(slots)));
                        }
                    }
                    self.events.send(AppEvent::SlotWritten(result.map_err(|e| e.to_string())));
                }
            }
        }
        self.disconnect();
    }

    /// Connects, reports how that went, and returns the same status.
    fn connect(&mut self) -> CameraStatus {
        if self.camera.is_some() {
            return CameraStatus::Connecting;
        }
        self.loaded = None;
        self.events.send(AppEvent::Camera(CameraStatus::Connecting));
        let status = match open_camera() {
            Ok(camera) => {
                let status = CameraStatus::Connected {
                    model: camera.info.model.clone(),
                    firmware: camera.info.firmware.clone(),
                    mode: camera.mode.label(),
                    ready: camera.info.can_convert() && camera.require_conversion_mode().is_ok(),
                };
                self.events.log(format!(
                    "Connected to {} (firmware {}), mode: {}.",
                    camera.info.model,
                    camera.info.firmware,
                    camera.mode.label()
                ));
                self.camera = Some(camera);
                status
            }
            Err(Error::NoCamera) => CameraStatus::NotFound,
            Err(Error::Busy { holder }) => {
                self.events.log(Error::Busy { holder: holder.clone() }.to_string());
                CameraStatus::Busy { holder }
            }
            Err(e) => {
                self.events.log(format!("Could not connect: {e}"));
                CameraStatus::Failed(e.to_string())
            }
        };
        self.events.send(AppEvent::Camera(status.clone()));
        status
    }

    fn disconnect(&mut self) {
        if let Some(camera) = self.camera.take() {
            camera.close();
            self.events.log("Disconnected from the camera.");
        }
        self.loaded = None;
        self.events.send(AppEvent::Camera(CameraStatus::Disconnected));
    }

    /// Develops `raf` with `recipe` (or as shot) as a JPEG. Returns the image and any notes.
    fn develop(&mut self, raf: &Path, recipe: Option<&RecipeJob>, size: RenderSize) -> Result<(Vec<u8>, Vec<String>), Error> {
        self.develop_as(raf, recipe, size, xrp_camera::profile::output::JPEG)
    }

    /// As [`develop`](Self::develop), making the kind of file `output` says
    /// (see `profile::output`).
    fn develop_as(
        &mut self,
        raf: &Path,
        recipe: Option<&RecipeJob>,
        size: RenderSize,
        output: i32,
    ) -> Result<(Vec<u8>, Vec<String>), Error> {
        let camera = self
            .camera
            .as_mut()
            .ok_or_else(|| Error::Other("The camera is not connected.".into()))?;
        camera.require_conversion_mode()?;

        // Upload the RAF unless the camera already holds it.
        if self.loaded.as_ref().map(|l| l.raf.as_path()) != Some(raf) {
            self.loaded = None;
            let bytes = std::fs::read(raf)
                .map_err(|e| Error::Other(format!("Could not read {}: {e}", raf.display())))?;
            camera.upload_raf(&bytes)?;
            // Reading the profile is also how the camera reports a RAF it cannot use.
            let as_shot = Profile::from_bytes(camera.read_profile()?)
                .ok_or_else(|| Error::Other("The camera sent a settings block that is too short.".into()))?;
            self.events.send(AppEvent::AsShot { raf: raf.to_path_buf(), profile: as_shot.clone() });
            self.loaded = Some(Loaded { raf: raf.to_path_buf(), as_shot });
            self.profile_changed = false;
        }
        let as_shot = &self.loaded.as_ref().unwrap().as_shot;

        let mut notes = Vec::new();
        // Another kind of file than JPEG is a profile change of its own.
        let as_shot_as = |profile: &Profile| {
            let mut p = profile.clone();
            if output != xrp_camera::profile::output::JPEG {
                p.set(xrp_camera::profile::cell::FILE_TYPE, output);
            }
            p
        };
        let recipe = match (recipe, output == xrp_camera::profile::output::JPEG) {
            (Some(job), _) => Some(job.clone()),
            (None, true) => None,
            // The original look in another kind of file.
            (None, false) => Some(RecipeJob { file_name: String::new(), name: "as shot".into(), settings: Settings::default() }),
        };
        let recipe = recipe.as_ref();
        match recipe {
            Some(job) => {
                let mut applied = apply::apply(&job.settings, as_shot);
                applied.profile = as_shot_as(&applied.profile);
                notes = applied.notes;
                // From here the camera's profile may differ from as shot, even if the write fails.
                self.profile_changed = true;
                camera.write_profile(&applied.profile.to_host_write()).map_err(|e| match e {
                    Error::Refused { code, .. } => Error::Other(format!(
                        "The camera refused the settings in \"{}\" (code {code:#06x}). \
                         It may use a setting this camera does not have.",
                        job.name
                    )),
                    e => e,
                })?;
                // Read back and report anything the camera did not take.
                if let Some(now) = camera.read_profile().ok().and_then(Profile::from_bytes) {
                    for (index, wanted, got) in applied.profile.differences(&now) {
                        let changed_by_recipe = as_shot.get(index) != Some(wanted) && index != xrp_camera::profile::cell::FILE_TYPE;
                        if changed_by_recipe {
                            notes.push(format!(
                                "The camera did not accept {} (asked for {wanted}, it kept {got}).",
                                apply::cell_name(index)
                            ));
                        }
                    }
                }
            }
            None => {
                if self.profile_changed {
                    camera.write_profile(&as_shot.to_host_write())?;
                    self.profile_changed = false;
                }
            }
        }
        Ok((camera.develop(size)?, notes))
    }

    fn connected(&mut self) -> Result<&mut Camera<AnyTransport>, Error> {
        self.camera.as_mut().ok_or_else(|| Error::Other("The camera is not connected.".into()))
    }

    fn read_slots(&mut self) -> Result<Vec<SlotInfo>, Error> {
        if let Some(layout) = self.blob_layout() {
            // Only the names can be read from these bodies' settings backup.
            let blob = self.read_backup_fresh()?;
            let names = xrp_recipes::blob::bank_names(&layout, &blob);
            return Ok((0..layout.slots)
                .map(|i| {
                    let read = slots::SlotRead {
                        number: i as u16 + 1,
                        name: names.get(i).cloned().unwrap_or_default(),
                        values: Vec::new(),
                    };
                    SlotInfo { settings: Settings::default(), read }
                })
                .collect());
        }
        let slots = self.connected()?.read_slots()?;
        Ok(slots.into_iter().map(|read| SlotInfo { settings: slot::settings_of(&read), read }).collect())
    }

    /// The settings-backup slot layout, for a body that has no slot
    /// properties but whose backup layout is known (X100F, X-T3, …).
    fn blob_layout(&mut self) -> Option<xrp_recipes::blob::BankLayout> {
        let camera = self.camera.as_ref()?;
        let has_properties = camera.info.properties.contains(&slots::prop::SELECT);
        if has_properties {
            return None;
        }
        xrp_recipes::blob::bank_layout(&camera.info.model)
    }

    /// Ends the session and opens a new one. The camera turns down a
    /// settings download and upload in one session, so they are kept apart.
    fn reconnect(&mut self) -> Result<(), Error> {
        if let Some(camera) = self.camera.take() {
            camera.close();
        }
        self.loaded = None;
        std::thread::sleep(std::time::Duration::from_millis(600));
        self.camera = Some(open_camera()?);
        Ok(())
    }

    /// Downloads the settings backup in a session of its own.
    fn read_backup_fresh(&mut self) -> Result<Vec<u8>, Error> {
        let blob = self.connected()?.read_backup()?;
        self.reconnect()?;
        Ok(blob)
    }

    /// Saves a copy of the camera's settings next to the Recipes folder
    /// before changing them, and returns where it went.
    fn keep_safety_copy(&self, blob: &[u8]) -> Result<PathBuf, Error> {
        let model = xrp_camera::backup::model_of(blob).unwrap_or_else(|| "camera".into());
        let folder = crate::paths::camera_settings_folder();
        std::fs::create_dir_all(&folder).map_err(|e| Error::Other(format!("Could not make {}: {e}", folder.display())))?;
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let path = folder.join(format!("{model} settings before a change {stamp}.bin"));
        craft_atomic::atomic_write(&path, blob).map_err(|e| Error::Other(format!("Could not save {}: {e}", path.display())))?;
        Ok(path)
    }

    /// Writes patches into the camera's settings through its backup:
    /// download, keep a safety copy, patch, upload, read back. Returns the
    /// offsets the camera did not keep, and where the safety copy is.
    fn patch_settings(
        &mut self,
        size: usize,
        checksum: xrp_recipes::blob::Checksum,
        volatile: &[usize],
        make: impl FnOnce(&[u8]) -> Result<Vec<xrp_recipes::blob::Patch>, String>,
    ) -> Result<(Vec<usize>, PathBuf), Error> {
        let before = self.read_backup_fresh()?;
        let safety = self.keep_safety_copy(&before)?;
        let patches = make(&before).map_err(Error::Other)?;
        let after = xrp_recipes::blob::apply(&before, size, checksum, &patches).map_err(Error::Other)?;
        self.connected()?.restore_backup(&after)?;
        self.reconnect()?;
        let check = self.read_backup_fresh()?;
        Ok((xrp_recipes::blob::not_kept(&patches, &check, volatile), safety))
    }

    /// Stores a recipe in slot `number` of a body without slot properties.
    fn upload_through_backup(
        &mut self,
        layout: xrp_recipes::blob::BankLayout,
        number: u16,
        name: &str,
        job: &RecipeJob,
    ) -> Result<SlotReport, Error> {
        let index = number.saturating_sub(1) as usize;
        let (_, dropped) = xrp_recipes::blob::bank_patches(&layout, index, &job.settings).map_err(Error::Other)?;
        let settings = job.settings.clone();
        let wanted_name = slots::clean_name(name);
        let layout_for_patch = layout.clone();
        let (lost, safety) = self.patch_settings(layout.size, layout.checksum, layout.volatile, move |blob| {
            let (mut patches, _) = xrp_recipes::blob::bank_patches(&layout_for_patch, index, &settings)?;
            patches.extend(xrp_recipes::blob::name_patches(&layout_for_patch, index, blob, &wanted_name));
            Ok(patches)
        })?;
        let mut lines = vec![format!("Uploaded \"{}\" to C{number} through the camera's settings backup (untested on this body: please check the slot on the camera).", job.name)];
        if !dropped.is_empty() {
            lines.push(format!("This camera's slots cannot hold: {}.", dropped.join(", ")));
        }
        if !lost.is_empty() {
            lines.push(format!("The camera did not keep {} of the changed bytes.", lost.len()));
        }
        lines.push(format!("A copy of the camera's settings from before the change is in {} (it holds the serial number: keep it private).", safety.display()));
        Ok(SlotReport { complete: lost.is_empty(), lines, backup: None })
    }

    /// Stores a recipe on a film-simulation dial position (X-E5).
    fn write_dial(&mut self, position: u16, job: &RecipeJob) -> Result<SlotReport, Error> {
        let model = self.connected()?.info.model.clone();
        let layout = xrp_recipes::blob::dial_layout(&model)
            .ok_or_else(|| Error::Other(format!("The {model}'s film-simulation dial positions are not mapped yet.")))?;
        let index = position.saturating_sub(1) as usize;
        let (_, dropped) = xrp_recipes::blob::dial_patches(&layout, index, &job.settings).map_err(Error::Other)?;
        let settings = job.settings.clone();
        let layout_for_patch = layout.clone();
        let volatile = [0x120usize, 0x121];
        let (lost, safety) = self.patch_settings(layout.size, layout.checksum, &volatile, move |_| {
            xrp_recipes::blob::dial_patches(&layout_for_patch, index, &settings).map(|(p, _)| p)
        })?;
        let mut lines = vec![format!("Put \"{}\" on dial position FS{position} (untested: please check it on the camera).", job.name)];
        if !dropped.is_empty() {
            lines.push(format!("Dial positions cannot hold: {}.", dropped.join(", ")));
        }
        if !lost.is_empty() {
            lines.push(format!("The camera did not keep {} of the changed bytes.", lost.len()));
        }
        lines.push(format!("A copy of the camera's settings from before the change is in {}.", safety.display()));
        Ok(SlotReport { complete: lost.is_empty(), lines, backup: None })
    }

    /// Saves the camera's whole settings to a file. Returns the model.
    fn backup_settings(&mut self, dest: &Path) -> Result<String, Error> {
        let blob = self.read_backup_fresh()?;
        craft_atomic::atomic_write(dest, &blob).map_err(|e| Error::Other(format!("Could not save {}: {e}", dest.display())))?;
        Ok(xrp_camera::backup::model_of(&blob).unwrap_or_else(|| "camera".into()))
    }

    /// Puts settings saved earlier back, after checking they are this body's.
    fn restore_settings(&mut self, source: &Path) -> Result<(), Error> {
        let blob = std::fs::read(source).map_err(|e| Error::Other(format!("Could not read {}: {e}", source.display())))?;
        let current = self.read_backup_fresh()?;
        if let Some(why) = xrp_camera::backup::check_restore(&blob, &current) {
            return Err(Error::Other(why));
        }
        self.keep_safety_copy(&current)?;
        self.connected()?.restore_backup(&blob)?;
        self.reconnect()
    }

    /// Stores a recipe in a custom slot: reads the slot, saves what it holds
    /// as a backup file, writes the name and settings, and reads them back.
    fn upload_to_slot(
        &mut self,
        number: u16,
        name: &str,
        job: &RecipeJob,
        backup_folder: &Path,
    ) -> Result<SlotReport, Error> {
        if let Some(layout) = self.blob_layout() {
            return self.upload_through_backup(layout, number, name, job);
        }
        let camera = self.connected()?;
        let model = camera.info.model.clone();
        let before = camera.read_slot(number)?;

        // Back up first. If the backup cannot be saved, nothing is changed.
        let old_name = match before.name.trim() {
            "" => format!("C{number}"),
            name => name.to_string(),
        };
        let description = format!(
            "Backup of camera slot C{number} (\"{old_name}\"), saved before \"{}\" was uploaded to it.",
            job.name
        );
        let text = Recipe::build(&old_name, &model, &description, &slot::settings_of(&before).to_fields());
        let backup = library::write_recipe_file(backup_folder, &format!("C{number} backup - {old_name}"), &text)
            .map_err(|e| {
                Error::Other(format!("Could not save a backup of slot C{number}, so nothing was changed. {e}"))
            })?;

        let plan = slot::plan(&job.settings, &before);
        let wanted_name = slots::clean_name(name);
        let written = camera.write_slot(number, Some(&wanted_name), &plan.writes)?;

        let problems = slot::problems(&written.outcomes);
        let stored = written.outcomes.iter().filter(|o| slot::took(o)).count();
        let name_kept = written.name_after.trim() == wanted_name;
        let mut lines = vec![format!(
            "Uploaded \"{}\" to C{number}: {stored} of {} settings stored.",
            job.name,
            written.outcomes.len()
        )];
        if name_kept {
            lines.push(format!("The slot is now named \"{wanted_name}\"."));
        } else {
            lines.push(format!(
                "The name was not stored: the slot is called \"{}\" (answer code {:#06x}).",
                written.name_after.trim(),
                written.name_response.unwrap_or(0)
            ));
        }
        lines.extend(problems.iter().cloned());
        lines.extend(plan.notes.iter().cloned());
        lines.push(format!("What the slot held before was saved as \"{backup}\"."));
        Ok(SlotReport { complete: problems.is_empty() && name_kept, lines, backup: Some(backup) })
    }

    /// After a transport-level failure the session cannot be trusted: drop
    /// the connection and say so.
    fn drop_if_lost(&mut self, error: &Error) {
        let lost = matches!(error, Error::Timeout(_))
            || (matches!(error, Error::Other(_)) && self.camera.as_mut().map(|c| !c.is_alive()).unwrap_or(false));
        if lost && self.camera.is_some() {
            self.camera = None;
            self.loaded = None;
            self.events.log("Lost the connection to the camera.");
            self.events.send(AppEvent::Camera(CameraStatus::Failed(
                "The camera stopped answering. Switch it off and on, then connect again.".into(),
            )));
        }
    }

    fn fail(&mut self, key: PreviewKey, error: Error, export: bool) {
        // After a transport-level failure the session cannot be trusted.
        let lost = matches!(error, Error::Timeout(_))
            || (matches!(error, Error::Other(_)) && self.camera.as_mut().map(|c| !c.is_alive()).unwrap_or(false));
        self.events.send(AppEvent::DevelopFailed { key, message: error.to_string(), export });
        if lost && self.camera.is_some() {
            self.camera = None;
            self.loaded = None;
            self.events.log("Lost the connection to the camera.");
            self.events.send(AppEvent::Camera(CameraStatus::Failed(
                "The camera stopped answering. Switch it off and on, then connect again.".into(),
            )));
        }
    }
}

/// Saves a developed picture, turned as the user turned the photo and made
/// small, as a recipe's sample.
fn save_sample(jpeg: &[u8], orientation: Orientation, dest: &Path) -> Result<(), Error> {
    let recorded = xrp_camera::exif::parse_jpeg(jpeg).map(|e| e.orientation).unwrap_or(1);
    let image = crate::jpeg::decode_at_least(jpeg, crate::samples::SAMPLE_SIZE)
        .map_err(|e| Error::Other(format!("Could not read the developed image: {e}")))?;
    let image = orientation.apply(Orientation::from_exif(recorded).apply(image));
    let size = crate::samples::SAMPLE_SIZE;
    let small = crate::resize::fit(&image.to_rgb8(), size, crate::resize::Quality::Fast);
    let out = crate::jpeg::encode(&small, 88, None)
        .map_err(|e| Error::Other(format!("Could not save the sample picture: {e}")))?;
    if let Some(dir) = dest.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    craft_atomic::atomic_write(dest, &out).map_err(|e| Error::Other(format!("Could not save {}: {e}", dest.display())))
}

/// A developed JPEG as pixels, turned upright as the camera recorded.
pub fn decode_rgb(jpeg: &[u8]) -> Result<image::RgbImage, Error> {
    let recorded = xrp_camera::exif::parse_jpeg(jpeg).map(|e| e.orientation).unwrap_or(1);
    let img = crate::jpeg::decode(jpeg).map_err(|e| Error::Other(format!("Could not read the developed image: {e}")))?;
    Ok(Orientation::from_exif(recorded).apply(img).to_rgb8())
}

fn decode(jpeg: &[u8]) -> Result<ColorImage, Error> {
    let recorded = xrp_camera::exif::parse_jpeg(jpeg).map(|e| e.orientation).unwrap_or(1);
    let img = crate::jpeg::decode(jpeg)
        .map_err(|e| Error::Other(format!("Could not read the developed image: {e}")))?;
    let img = Orientation::from_exif(recorded).apply(img).to_rgb8();
    Ok(ColorImage::from_rgb([img.width() as usize, img.height() as usize], img.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::border::Border;

    fn finish(orientation: Orientation, border: Border) -> Finish {
        Finish { orientation, crop: None, border, options: Default::default(), meta: Default::default() }
    }

    fn photo(orientation: u16) -> Vec<u8> {
        // A 4×2 picture: left half dark, right half bright.
        let mut img = image::RgbImage::new(4, 2);
        for (x, _, p) in img.enumerate_pixels_mut() {
            *p = image::Rgb(if x < 2 { [10, 10, 10] } else { [240, 240, 240] });
        }
        let jpeg = crate::jpeg::encode(&img, 100, None).unwrap();
        xrp_camera::exif::carry_over_upright(&xrp_camera::exif::test_jpeg(orientation, &[]), &jpeg)
            .into_iter()
            .collect::<Vec<u8>>()
    }

    #[test]
    fn a_sample_picture_is_saved_small_and_upright() {
        // A 1200×800 picture recorded as "turn 90° to view".
        let img = image::RgbImage::from_pixel(1200, 800, image::Rgb([120, 90, 60]));
        let jpeg = crate::jpeg::encode(&img, 90, None).unwrap();
        let jpeg = xrp_camera::exif::carry_over_upright(&xrp_camera::exif::test_jpeg(1, &[]), &jpeg);
        let dir = std::env::temp_dir().join(format!("xrb-sample-test-{}", std::process::id()));
        let dest = dir.join("Samples").join("Campfire.FP1.jpg");
        save_sample(&jpeg, Orientation::default().rotated_cw(), &dest).unwrap();
        let saved = crate::jpeg::decode(&std::fs::read(&dest).unwrap()).unwrap();
        assert_eq!((saved.width(), saved.height()), (347, 520));
        assert!(save_sample(b"not a picture", Orientation::default(), &dest).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_the_newest_preview_request_per_copy_is_kept() {
        let job = |name: &str| {
            let mut settings = Settings::default();
            settings.highlight = Some(name.len() as i32);
            Some(RecipeJob { file_name: name.into(), name: name.into(), settings })
        };
        let preview = |slot: usize, recipe: Option<RecipeJob>| CameraCommand::Preview {
            slot,
            raf: PathBuf::from("/photos/a.RAF"),
            recipe,
        };
        let mut queue: std::collections::VecDeque<CameraCommand> = [
            preview(0, None),
            preview(1, job("one")),
            CameraCommand::Connect,
            preview(1, job("three")),
            preview(2, job("one")),
            preview(1, job("fifteen")),
        ]
        .into_iter()
        .collect();
        let skipped = drop_superseded_previews(&mut queue);

        let kept: Vec<String> = queue
            .iter()
            .map(|c| match c {
                CameraCommand::Preview { slot, recipe, .. } => {
                    format!("{slot}:{}", recipe.as_ref().map(|r| r.name.as_str()).unwrap_or("original"))
                }
                _ => "other".into(),
            })
            .collect();
        assert_eq!(kept, vec!["0:original", "other", "2:one", "1:fifteen"]);
        // "three" was replaced and nobody else wants it. "one" was replaced
        // for copy 1 but copy 2 still wants it, so it is not reported.
        let names: Vec<Option<String>> = skipped.into_iter().map(|k| k.recipe).collect();
        assert_eq!(names, vec![Some("three".to_string())]);
    }

    #[test]
    fn an_unturned_export_is_the_cameras_file_untouched() {
        let jpeg = photo(1);
        assert_eq!(finish(Orientation::default(), Border::default()).apply(jpeg.clone()).unwrap(), jpeg);
    }

    #[test]
    fn a_turned_export_has_turned_pixels_and_keeps_the_details() {
        let out = finish(Orientation::default().rotated_cw(), Border::default()).apply(photo(1)).unwrap();
        let image = crate::jpeg::decode(&out).unwrap().to_rgb8();
        assert_eq!(image.dimensions(), (2, 4), "a quarter turn swaps width and height");
        // The dark left half is now the top half.
        assert!(image.get_pixel(0, 0)[0] < 60 && image.get_pixel(1, 3)[0] > 190);
        let exif = xrp_camera::exif::parse_jpeg(&out).unwrap();
        assert_eq!((exif.model.as_str(), exif.orientation), ("X-T4", 1));

        // A 50% border on a 4×2 picture adds 1 pixel all round, in white.
        let framed =
            finish(Orientation::default(), Border { on: true, percent: 50.0, ..Default::default() }).apply(photo(1)).unwrap();
        let image = crate::jpeg::decode(&framed).unwrap().to_rgb8();
        assert_eq!((image.width(), image.height()), (6, 4));
        assert!(image.get_pixel(0, 0)[0] > 240 && image.get_pixel(1, 1)[0] < 60 && image.get_pixel(5, 3)[0] > 240);
        assert_eq!(xrp_camera::exif::parse_jpeg(&framed).unwrap().model, "X-T4");

        let mirrored = finish(Orientation::default().flipped_horizontally(), Border::default()).apply(photo(1)).unwrap();
        let image = crate::jpeg::decode(&mirrored).unwrap().to_rgb8();
        assert!(image.get_pixel(0, 0)[0] > 190 && image.get_pixel(3, 0)[0] < 60);
    }
}
