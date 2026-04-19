//! Sandbox module for VM-based isolation

use std::path::PathBuf;
use std::sync::Arc;

use crate::config::SandboxConfig;
use crate::error::{Error, Result};

pub mod fs;

/// Sandbox for isolated agent execution
pub struct Sandbox {
    config: Arc<SandboxConfig>,
}

impl Sandbox {
    /// Create a new sandbox
    pub fn new(config: Arc<SandboxConfig>) -> Result<Self> {
        if config.enabled {
            // Verify kernel and rootfs exist
            if !config.kernel_path.exists() {
                return Err(Error::sandbox(format!(
                    "Kernel not found at {:?}",
                    config.kernel_path
                )));
            }
            if !config.rootfs_path.exists() {
                return Err(Error::sandbox(format!(
                    "Rootfs not found at {:?}",
                    config.rootfs_path
                )));
            }
        }

        Ok(Self { config })
    }

    /// Check if sandboxing is enabled
    pub fn is_enabled(&self) -> bool {
        self.config.enabled
    }

    /// Get the kernel path
    pub fn kernel_path(&self) -> &PathBuf {
        &self.config.kernel_path
    }

    /// Get the rootfs path
    pub fn rootfs_path(&self) -> &PathBuf {
        &self.config.rootfs_path
    }

    /// Get VM resource limits
    pub fn vm_limits(&self) -> &crate::config::VmLimits {
        &self.config.vm_limits
    }
}

/// Configuration for a specific VM instance
#[derive(Debug, Clone)]
pub struct VmInstanceConfig {
    /// VM ID
    pub id: String,

    /// Kernel path
    pub kernel_path: PathBuf,

    /// Rootfs path (may be overlay for this session)
    pub rootfs_path: PathBuf,

    /// Number of vCPUs
    pub vcpus: u8,

    /// Memory in MB
    pub memory_mb: u32,

    /// vsock CID for communication
    pub vsock_cid: u32,

    /// vsock port for agent communication
    pub vsock_port: u32,

    /// Environment variables for the VM
    pub env_vars: Vec<(String, String)>,
}

/// Handle to a running VM
pub struct VmHandle {
    config: VmInstanceConfig,
    // TODO: Add Firecracker-specific handle when fctools is integrated
}

impl VmHandle {
    /// Get the vsock address for connecting to this VM
    pub fn vsock_addr(&self) -> String {
        format!(
            "vsock://{}:{}",
            self.config.vsock_cid, self.config.vsock_port
        )
    }

    /// Check if the VM is still running
    pub async fn is_running(&self) -> bool {
        // TODO: Implement health check via vsock
        true
    }

    /// Initialize Goose in the VM for a session
    pub async fn init_goose(&self, session: &crate::session::Session) -> Result<()> {
        // TODO: Send init command via vsock
        tracing::info!(
            "Initializing Goose in VM {} for session {}",
            self.config.id,
            session.id
        );
        Ok(())
    }

    /// Stream a message to the VM and get SSE response
    pub async fn stream_message(
        &self,
        _content: String,
    ) -> Result<impl futures::Stream<Item = Result<crate::agent::StreamEvent>>> {
        // TODO: Implement streaming via vsock
        use futures::stream;
        Ok(stream::empty())
    }
}

/// VM status
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VmStatus {
    /// VM is being created
    Creating,

    /// VM is running and ready
    Running,

    /// VM is busy processing a request
    Busy,

    /// VM is shutting down
    ShuttingDown,

    /// VM has stopped
    Stopped,

    /// VM encountered an error
    Error,
}

/// Builder for VM instance configuration
pub struct VmConfigBuilder {
    config: VmInstanceConfig,
}

impl VmConfigBuilder {
    /// Create a new builder from sandbox defaults
    pub fn new(sandbox: &Sandbox) -> Self {
        Self {
            config: VmInstanceConfig {
                id: uuid::Uuid::new_v4().to_string(),
                kernel_path: sandbox.kernel_path().clone(),
                rootfs_path: sandbox.rootfs_path().clone(),
                vcpus: sandbox.vm_limits().vcpus,
                memory_mb: sandbox.vm_limits().memory_mb,
                vsock_cid: 0, // Will be assigned by pool
                vsock_port: 5000,
                env_vars: vec![],
            },
        }
    }

    /// Set the VM ID
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.config.id = id.into();
        self
    }

    /// Set a custom rootfs (for session overlays)
    pub fn rootfs(mut self, path: PathBuf) -> Self {
        self.config.rootfs_path = path;
        self
    }

    /// Set vsock CID
    pub fn vsock_cid(mut self, cid: u32) -> Self {
        self.config.vsock_cid = cid;
        self
    }

    /// Set vsock port
    pub fn vsock_port(mut self, port: u32) -> Self {
        self.config.vsock_port = port;
        self
    }

    /// Add an environment variable
    pub fn env_var(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.config.env_vars.push((key.into(), value.into()));
        self
    }

    /// Build the configuration
    pub fn build(self) -> VmInstanceConfig {
        self.config
    }
}
