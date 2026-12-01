//! Windows renewal adapter. Certificate policy remains in rwi-link-trust;
//! every file operation is delegated to the native user-ACL/HANDLE layer.
use rwi_link_trust::{RenewalReport, RenewalStore};
use rwi_windows::agent_binding::PrivateDirectory;
use std::{
    io,
    path::{Component, Path, PathBuf},
};

#[derive(Clone)]
pub struct WindowsRenewalStore {
    root: PathBuf,
}

impl WindowsRenewalStore {
    pub fn open(root: &Path) -> io::Result<Self> {
        if !root.is_absolute()
            || root
                .components()
                .any(|c| matches!(c, Component::CurDir | Component::ParentDir))
        {
            return Err(io::Error::other("renewal_root_must_be_absolute_local_path"));
        }
        PrivateDirectory::open(root).map_err(|e| io::Error::other(e.to_string()))?;
        Ok(Self {
            root: root.to_owned(),
        })
    }

    fn checked_parent_and_name<'a>(&self, path: &'a Path) -> io::Result<(&'a Path, &'a str)> {
        let relative = path
            .strip_prefix(&self.root)
            .map_err(|_| io::Error::other("renewal_path_outside_bundle"))?;
        let parts = relative.components().collect::<Vec<_>>();
        let allowed = match parts.as_slice() {
            [Component::Normal(name)] => matches!(
                name.to_str(),
                Some("renewal.json" | "renewal.lock" | "ca.der" | "ca-private-key.der")
            ),
            [Component::Normal(role), Component::Normal(name)] => {
                matches!(role.to_str(), Some("agent" | "controller" | "model"))
                    && matches!(
                        name.to_str(),
                        Some("ca.der" | "certificate.der" | "private-key.der")
                    )
            }
            _ => false,
        };
        if !allowed {
            return Err(io::Error::other("renewal_path_not_in_fixed_bundle_layout"));
        }
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::other("renewal_path_parent_missing"))?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| io::Error::other("renewal_file_name_invalid"))?;
        Ok((parent, name))
    }
}

impl RenewalStore for WindowsRenewalStore {
    fn clone_store(&self) -> Box<dyn RenewalStore> {
        Box::new(self.clone())
    }

    fn read_private(&self, path: &Path, cap: usize) -> io::Result<Vec<u8>> {
        let (parent, name) = self.checked_parent_and_name(path)?;
        PrivateDirectory::open(parent)
            .and_then(|dir| dir.read(name, cap))
            .map_err(|e| io::Error::other(e.to_string()))
    }

    fn acquire_lock(&self, root: &Path) -> io::Result<Box<dyn Send>> {
        if root != self.root {
            return Err(io::Error::other("renewal_lock_root_mismatch"));
        }
        let dir = PrivateDirectory::open(root).map_err(|e| io::Error::other(e.to_string()))?;
        Ok(Box::new(
            dir.lock_exclusive("renewal.lock")
                .map_err(|e| io::Error::other(e.to_string()))?,
        ))
    }

    fn replace_private(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let (parent, name) = self.checked_parent_and_name(path)?;
        if name != "certificate.der" {
            return Err(io::Error::other("renewal_replacement_not_leaf_certificate"));
        }
        PrivateDirectory::open(parent)
            .and_then(|dir| dir.replace_existing(name, bytes, 64 * 1024))
            .map_err(|e| io::Error::other(e.to_string()))
    }
}

pub fn renewal_status(root: &Path) -> io::Result<RenewalReport> {
    let store = WindowsRenewalStore::open(root)?;
    rwi_link_trust::renewal_status_with(root, &store)
}

pub fn renew_if_due(root: &Path) -> io::Result<RenewalReport> {
    let store = WindowsRenewalStore::open(root)?;
    rwi_link_trust::renew_if_due_with(root, &store)
}
