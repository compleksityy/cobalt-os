//! The boundary between the session and whatever puts pixels on the screen.
//!
//! Two hosts exist today:
//!
//! - [`HeadlessHost`] keeps the surfaces in memory and can write them to PNG.
//!   Tests use it, and so does the preview command on a machine with no
//!   compositor.
//! - `GtkLayerShellHost`, in `gtk_host`, creates one libgtk4-layer-shell window
//!   per surface. It only builds on Linux.
//!
//! The session never learns which one it has.

use crate::render::SurfaceImage;
use std::collections::BTreeMap;
use std::path::PathBuf;
use system_wayland::{CompositorReport, Role, SurfaceSpec};

/// A host that could not do what the session asked.
#[derive(Debug, thiserror::Error)]
pub enum HostError {
    #[error("cannot create the {role} surface: {reason}")]
    Create { role: Role, reason: String },
    #[error("cannot update the {role} surface: {reason}")]
    Update { role: Role, reason: String },
    #[error("the compositor cannot host the desktop: {0}")]
    Unsupported(String),
}

/// What the session needs from a display host.
pub trait SurfaceHost {
    /// What this host can offer on the running compositor.
    fn capabilities(&self) -> CompositorReport;

    /// Create a surface. The host may keep the spec.
    fn create(&mut self, spec: &SurfaceSpec) -> Result<(), HostError>;

    /// Replace the contents of a surface.
    fn update(&mut self, spec: &SurfaceSpec, image: &SurfaceImage) -> Result<(), HostError>;

    /// Remove a surface. Removing a surface that does not exist is not an error:
    /// surfaces are recreated on display changes.
    fn destroy(&mut self, role: Role);

    /// Show everything that changed since the last present.
    fn present(&mut self) -> Result<(), HostError>;

    /// Remove every surface. The default is enough for most hosts.
    fn destroy_all(&mut self) {
        for role in Role::ALL {
            self.destroy(role);
        }
    }
}

/// A host that keeps surfaces in memory.
///
/// With a directory, `present` also writes one PNG per surface, which is how a
/// desktop is reviewed on a machine that has no compositor.
#[derive(Debug)]
pub struct HeadlessHost {
    capabilities: CompositorReport,
    dir: Option<PathBuf>,
    specs: BTreeMap<Role, SurfaceSpec>,
    images: BTreeMap<Role, SurfaceImage>,
    /// Counted so a test can prove that unchanged surfaces are not redrawn.
    pub creates: usize,
    pub updates: usize,
    pub presents: usize,
    pub destroys: usize,
    pub last_presented: Vec<Role>,
}

impl HeadlessHost {
    pub fn new(capabilities: CompositorReport) -> Self {
        Self {
            capabilities,
            dir: None,
            specs: BTreeMap::new(),
            images: BTreeMap::new(),
            creates: 0,
            updates: 0,
            presents: 0,
            destroys: 0,
            last_presented: Vec::new(),
        }
    }

    /// A host that claims a fully capable compositor, for tests and previews.
    pub fn preview() -> Self {
        Self::new(CompositorReport::from_globals(
            system_wayland::Globals::new([
                "wl_compositor",
                "wl_shm",
                "xdg_wm_base",
                system_wayland::LAYER_SHELL_GLOBAL,
            ]),
        ))
    }

    pub fn with_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.dir = Some(dir.into());
        self
    }

    pub fn image(&self, role: Role) -> Option<&SurfaceImage> {
        self.images.get(&role)
    }

    pub fn spec(&self, role: Role) -> Option<&SurfaceSpec> {
        self.specs.get(&role)
    }

    pub fn roles(&self) -> Vec<Role> {
        self.specs.keys().copied().collect()
    }

    pub fn total_surface_bytes(&self) -> usize {
        self.images.values().map(|i| i.memory_bytes()).sum()
    }
}

impl SurfaceHost for HeadlessHost {
    fn capabilities(&self) -> CompositorReport {
        self.capabilities.clone()
    }

    fn create(&mut self, spec: &SurfaceSpec) -> Result<(), HostError> {
        self.specs.insert(spec.role, spec.clone());
        self.creates += 1;
        Ok(())
    }

    fn update(&mut self, spec: &SurfaceSpec, image: &SurfaceImage) -> Result<(), HostError> {
        self.specs.insert(spec.role, spec.clone());
        self.images.insert(spec.role, image.clone());
        self.updates += 1;
        Ok(())
    }

    fn destroy(&mut self, role: Role) {
        if self.specs.remove(&role).is_some() {
            self.destroys += 1;
        }
        self.images.remove(&role);
    }

    fn present(&mut self) -> Result<(), HostError> {
        self.presents += 1;
        if let Some(dir) = self.dir.clone() {
            std::fs::create_dir_all(&dir).map_err(|e| HostError::Update {
                role: Role::Wallpaper,
                reason: format!("cannot create {}: {e}", dir.display()),
            })?;
            for (role, image) in &self.images {
                let path = dir.join(format!("{}.png", role.id()));
                image.save_png(&path).map_err(|reason| HostError::Update {
                    role: *role,
                    reason,
                })?;
            }
        }
        self.last_presented = self.images.keys().copied().collect();
        Ok(())
    }
}
