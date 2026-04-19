//! Configuration for VetAnvil Goose

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// Main configuration for Goose
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Server configuration
    #[serde(default)]
    pub server: ServerConfig,

    /// LLM provider configuration
    #[serde(default)]
    pub provider: ProviderConfig,

    /// Extension configuration
    #[serde(default)]
    pub extensions: ExtensionsConfig,

    /// Session configuration
    #[serde(default)]
    pub session: SessionConfig,

    /// Sandbox configuration
    #[serde(default)]
    pub sandbox: SandboxConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            server: ServerConfig::default(),
            provider: ProviderConfig::default(),
            extensions: ExtensionsConfig::default(),
            session: SessionConfig::default(),
            sandbox: SandboxConfig::default(),
        }
    }
}

impl Config {
    /// Load configuration from a YAML file
    pub fn from_file(path: PathBuf) -> crate::Result<Self> {
        let content = std::fs::read_to_string(&path)
            .map_err(|e| crate::Error::config(format!("Failed to read config file: {e}")))?;
        
        let config: Config = serde_yaml::from_str(&content)
            .map_err(|e| crate::Error::config(format!("Failed to parse config: {e}")))?;
        
        Ok(config)
    }

    /// Load configuration from environment variables
    pub fn from_env() -> crate::Result<Self> {
        let mut config = Config::default();

        // Server config
        if let Ok(port) = std::env::var("GOOSE_PORT") {
            config.server.port = port.parse()
                .map_err(|e| crate::Error::config(format!("Invalid GOOSE_PORT: {e}")))?;
        }

        if let Ok(bind) = std::env::var("GOOSE_BIND") {
            config.server.bind = bind;
        }

        // Provider config
        if let Ok(provider) = std::env::var("GOOSE_PROVIDER") {
            config.provider.name = provider;
        }

        if let Ok(api_key) = std::env::var("ANTHROPIC_API_KEY") {
            config.provider.api_key = Some(api_key);
        }

        if let Ok(model) = std::env::var("ANTHROPIC_MODEL") {
            config.provider.model = Some(model);
        }

        // Extension config
        if let Ok(extensions) = std::env::var("GOOSE_EXTENSIONS") {
            config.extensions.builtin = extensions.split(',').map(|s| s.to_string()).collect();
        }

        Ok(config)
    }
}

/// Server configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    /// Bind address
    #[serde(default = "default_bind")]
    pub bind: String,

    /// Port to listen on
    #[serde(default = "default_port")]
    pub port: u16,

    /// Enable CORS
    #[serde(default = "default_true")]
    pub cors: bool,

    /// Allowed origins for CORS
    #[serde(default)]
    pub allowed_origins: Vec<String>,

    /// Request timeout in seconds
    #[serde(default = "default_timeout")]
    pub timeout_seconds: u64,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind: default_bind(),
            port: default_port(),
            cors: true,
            allowed_origins: vec![],
            timeout_seconds: default_timeout(),
        }
    }
}

/// LLM provider configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    /// Provider name (anthropic, openai, ollama, etc.)
    #[serde(default = "default_provider")]
    pub name: String,

    /// API key
    pub api_key: Option<String>,

    /// Model to use
    pub model: Option<String>,

    /// Base URL for API (for custom endpoints)
    pub base_url: Option<String>,

    /// Additional provider-specific options
    #[serde(default)]
    pub options: HashMap<String, serde_json::Value>,
}

impl Default for ProviderConfig {
    fn default() -> Self {
        Self {
            name: default_provider(),
            api_key: None,
            model: None,
            base_url: None,
            options: HashMap::new(),
        }
    }
}

/// Extension configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionsConfig {
    /// Built-in extensions to enable
    #[serde(default)]
    pub builtin: Vec<String>,

    /// VetAnvil extensions configuration
    #[serde(default)]
    pub vetanvil: VetanvilExtensionsConfig,
}

impl Default for ExtensionsConfig {
    fn default() -> Self {
        Self {
            builtin: vec![
                "memory".to_string(),
                "developer".to_string(),
            ],
            vetanvil: VetanvilExtensionsConfig::default(),
        }
    }
}

/// VetAnvil-specific extension configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VetanvilExtensionsConfig {
    /// Document service URL
    #[serde(default = "default_document_service_url")]
    pub document_service_url: String,

    /// Profile service URL (typically api-rs)
    #[serde(default = "default_profile_service_url")]
    pub profile_service_url: String,

    /// Jobs service URL
    #[serde(default = "default_jobs_service_url")]
    pub jobs_service_url: String,

    /// Supabase URL for database access
    pub supabase_url: Option<String>,

    /// Supabase service role key
    pub supabase_key: Option<String>,
}

impl Default for VetanvilExtensionsConfig {
    fn default() -> Self {
        Self {
            document_service_url: default_document_service_url(),
            profile_service_url: default_profile_service_url(),
            jobs_service_url: default_jobs_service_url(),
            supabase_url: None,
            supabase_key: None,
        }
    }
}

/// Session configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionConfig {
    /// Session TTL in seconds
    #[serde(default = "default_session_ttl")]
    pub ttl_seconds: u64,

    /// Maximum number of sessions per user
    #[serde(default = "default_max_sessions")]
    pub max_per_user: usize,

    /// Maximum messages per session
    #[serde(default = "default_max_messages")]
    pub max_messages: usize,

    /// Working directory for sessions
    #[serde(default = "default_working_dir")]
    pub working_dir: PathBuf,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            ttl_seconds: default_session_ttl(),
            max_per_user: default_max_sessions(),
            max_messages: default_max_messages(),
            working_dir: default_working_dir(),
        }
    }
}

/// Sandbox configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxConfig {
    /// Enable sandboxing
    #[serde(default = "default_true")]
    pub enabled: bool,

    /// Firecracker kernel path
    #[serde(default = "default_kernel_path")]
    pub kernel_path: PathBuf,

    /// Firecracker rootfs base image
    #[serde(default = "default_rootfs_path")]
    pub rootfs_path: PathBuf,

    /// VM resource limits
    #[serde(default)]
    pub vm_limits: VmLimits,
}

impl Default for SandboxConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            kernel_path: default_kernel_path(),
            rootfs_path: default_rootfs_path(),
            vm_limits: VmLimits::default(),
        }
    }
}

/// VM resource limits
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VmLimits {
    /// Number of vCPUs
    #[serde(default = "default_vcpus")]
    pub vcpus: u8,

    /// Memory in MB
    #[serde(default = "default_memory_mb")]
    pub memory_mb: u32,

    /// Disk size in GB
    #[serde(default = "default_disk_gb")]
    pub disk_gb: u32,
}

impl Default for VmLimits {
    fn default() -> Self {
        Self {
            vcpus: default_vcpus(),
            memory_mb: default_memory_mb(),
            disk_gb: default_disk_gb(),
        }
    }
}

// Default value functions
fn default_bind() -> String {
    "0.0.0.0".to_string()
}

fn default_port() -> u16 {
    3007
}

fn default_timeout() -> u64 {
    300
}

fn default_provider() -> String {
    "anthropic".to_string()
}

fn default_document_service_url() -> String {
    "http://document-service-rs:3002".to_string()
}

fn default_profile_service_url() -> String {
    "http://api-rs:3000".to_string()
}

fn default_jobs_service_url() -> String {
    "http://jobs-service-rs:3003".to_string()
}

fn default_session_ttl() -> u64 {
    86400 // 24 hours
}

fn default_max_sessions() -> usize {
    10
}

fn default_max_messages() -> usize {
    1000
}

fn default_working_dir() -> PathBuf {
    PathBuf::from("/tmp")
}

fn default_kernel_path() -> PathBuf {
    PathBuf::from("/opt/vetanvil/vmlinux")
}

fn default_rootfs_path() -> PathBuf {
    PathBuf::from("/opt/vetanvil/rootfs-base.ext4")
}

fn default_vcpus() -> u8 {
    2
}

fn default_memory_mb() -> u32 {
    256
}

fn default_disk_gb() -> u32 {
    1
}

fn default_true() -> bool {
    true
}
