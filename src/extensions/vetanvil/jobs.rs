//! Jobs service MCP extension

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::agent::ToolDescription;
use crate::config::Config;
use crate::error::{Error, Result};
use crate::extensions::Extension;
use crate::messaging::{ToolCall, ToolResult};

/// MCP extension for job operations
pub struct JobsExtension {
    config: Arc<Config>,
    client: reqwest::Client,
}

impl JobsExtension {
    /// Create a new jobs extension
    pub async fn new(config: Arc<Config>) -> Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| Error::extension(format!("Failed to create HTTP client: {e}")))?;

        Ok(Self { config, client })
    }

    /// Get the jobs service URL
    fn service_url(&self) -> String {
        self.config.extensions.vetanvil.jobs_service_url.clone()
    }

    /// Search for jobs
    async fn search_jobs(
        &self,
        keywords: &str,
        location: Option<&str>,
        remote_only: bool,
    ) -> Result<Vec<Job>> {
        let mut url = format!("{}/jobs/search?keywords={}", self.service_url(), keywords);

        if let Some(location) = location {
            url.push_str(&format!("&location={}", location));
        }

        if remote_only {
            url.push_str("&remote=true");
        }

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| Error::network(format!("Failed to search jobs: {e}")))?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(Error::network(format!(
                "Jobs service error {}: {}",
                status, text
            )));
        }

        let jobs: Vec<Job> = response
            .json()
            .await
            .map_err(|e| Error::network(format!("Failed to decode JSON response: {e}")))?;

        Ok(jobs)
    }

    /// Get job details
    async fn get_job_details(&self, job_id: &str) -> Result<JobDetails> {
        let url = format!("{}/jobs/{}", self.service_url(), job_id);

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| Error::network(format!("Failed to get job details: {e}")))?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(Error::network(format!(
                "Jobs service error {}: {}",
                status, text
            )));
        }

        let details: JobDetails = response
            .json()
            .await
            .map_err(|e| Error::network(format!("Failed to decode JSON response: {e}")))?;

        Ok(details)
    }

    /// Save a job to favorites
    async fn save_job(&self, job_id: &str) -> Result<()> {
        let url = format!("{}/jobs/{}/save", self.service_url(), job_id);

        let response = self
            .client
            .post(&url)
            .send()
            .await
            .map_err(|e| Error::network(format!("Failed to save job: {e}")))?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(Error::network(format!(
                "Jobs service error {}: {}",
                status, text
            )));
        }

        Ok(())
    }

    /// Get saved jobs
    async fn get_saved_jobs(&self) -> Result<Vec<Job>> {
        let url = format!("{}/jobs/saved", self.service_url());

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| Error::network(format!("Failed to get saved jobs: {e}")))?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(Error::network(format!(
                "Jobs service error {}: {}",
                status, text
            )));
        }

        let jobs: Vec<Job> = response
            .json()
            .await
            .map_err(|e| Error::network(format!("Failed to decode JSON response: {e}")))?;

        Ok(jobs)
    }

    /// Get job recommendations
    async fn get_job_recommendations(&self) -> Result<Vec<Job>> {
        let url = format!("{}/jobs/recommendations", self.service_url());

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| Error::network(format!("Failed to get recommendations: {e}")))?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(Error::network(format!(
                "Jobs service error {}: {}",
                status, text
            )));
        }

        let jobs: Vec<Job> = response
            .json()
            .await
            .map_err(|e| Error::network(format!("Failed to decode JSON response: {e}")))?;

        Ok(jobs)
    }
}

#[async_trait]
impl Extension for JobsExtension {
    fn name(&self) -> &str {
        "vetanvil-jobs"
    }

    fn can_handle(&self, tool_name: &str) -> bool {
        matches!(
            tool_name,
            "search_jobs"
                | "get_job_details"
                | "save_job"
                | "get_saved_jobs"
                | "get_job_recommendations"
        )
    }

    async fn execute(&self, call: &ToolCall) -> Result<ToolResult> {
        match call.name.as_str() {
            "search_jobs" => {
                let keywords = call
                    .arguments
                    .get("keywords")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let location = call.arguments.get("location").and_then(|v| v.as_str());
                let remote_only = call
                    .arguments
                    .get("remote_only")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);

                match self.search_jobs(keywords, location, remote_only).await {
                    Ok(jobs) => {
                        let content = format_jobs_list(&jobs);
                        Ok(super::success_result(&call.id, content))
                    }
                    Err(e) => Ok(super::error_result(&call.id, e.to_string())),
                }
            }
            "get_job_details" => {
                let job_id = call
                    .arguments
                    .get("job_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");

                match self.get_job_details(job_id).await {
                    Ok(details) => {
                        let content = format_job_details(&details);
                        Ok(super::success_result(&call.id, content))
                    }
                    Err(e) => Ok(super::error_result(&call.id, e.to_string())),
                }
            }
            "save_job" => {
                let job_id = call
                    .arguments
                    .get("job_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");

                match self.save_job(job_id).await {
                    Ok(_) => Ok(super::success_result(
                        &call.id,
                        format!("Job {} saved to favorites", job_id),
                    )),
                    Err(e) => Ok(super::error_result(&call.id, e.to_string())),
                }
            }
            "get_saved_jobs" => match self.get_saved_jobs().await {
                Ok(jobs) => {
                    let content = format_jobs_list(&jobs);
                    Ok(super::success_result(&call.id, content))
                }
                Err(e) => Ok(super::error_result(&call.id, e.to_string())),
            },
            "get_job_recommendations" => match self.get_job_recommendations().await {
                Ok(jobs) => {
                    let content = format_recommendations(&jobs);
                    Ok(super::success_result(&call.id, content))
                }
                Err(e) => Ok(super::error_result(&call.id, e.to_string())),
            },
            _ => Err(Error::Tool(format!("Unknown tool: {}", call.name))),
        }
    }

    async fn tool_descriptions(&self) -> Result<Vec<ToolDescription>> {
        Ok(vec![
            ToolDescription {
                name: "search_jobs".to_string(),
                description: "Search for jobs by keywords, location, and remote options"
                    .to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "keywords": {
                            "type": "string",
                            "description": "Job keywords to search for (e.g., 'software engineer', 'project manager')",
                        },
                        "location": {
                            "type": "string",
                            "description": "Job location (city, state, or 'remote')",
                        },
                        "remote_only": {
                            "type": "boolean",
                            "description": "Only show remote positions",
                            "default": false
                        }
                    },
                    "required": ["keywords"]
                }),
            },
            ToolDescription {
                name: "get_job_details".to_string(),
                description: "Get detailed information about a specific job posting".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "job_id": {
                            "type": "string",
                            "description": "ID of the job to retrieve details for",
                        }
                    },
                    "required": ["job_id"]
                }),
            },
            ToolDescription {
                name: "save_job".to_string(),
                description: "Save a job to your favorites for later review".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "job_id": {
                            "type": "string",
                            "description": "ID of the job to save",
                        }
                    },
                    "required": ["job_id"]
                }),
            },
            ToolDescription {
                name: "get_saved_jobs".to_string(),
                description: "List all jobs you've saved to your favorites".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {}
                }),
            },
            ToolDescription {
                name: "get_job_recommendations".to_string(),
                description:
                    "Get personalized job recommendations based on your profile and documents"
                        .to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {}
                }),
            },
        ])
    }
}

// Formatting helpers
fn format_jobs_list(jobs: &[Job]) -> String {
    if jobs.is_empty() {
        return "No jobs found matching your criteria.".to_string();
    }

    let mut lines = vec![format!("Found {} jobs:", jobs.len())];
    for job in jobs {
        let location_str = if job.remote {
            "Remote".to_string()
        } else {
            job.location.clone()
        };
        lines.push(format!(
            "\n- {} at {} ({})",
            job.title, job.company, location_str
        ));
        lines.push(format!("  ID: {}", job.id));
        if let Some(ref salary) = job.salary_range {
            lines.push(format!("  Salary: {}", salary));
        }
        if job.veteran_friendly {
            lines.push("  [Veteran Friendly]".to_string());
        }
    }
    lines.join("\n")
}

fn format_job_details(details: &JobDetails) -> String {
    let mut lines = vec![format!("{} at {}", details.title, details.company)];

    let location_str = if details.remote {
        "Remote".to_string()
    } else {
        details.location.clone()
    };
    lines.push(format!("Location: {}", location_str));

    if let Some(ref salary) = details.salary_range {
        lines.push(format!("Salary: {}", salary));
    }

    if details.veteran_friendly {
        lines.push("\n[Veteran Friendly Employer]".to_string());
    }

    if let Some(ref clearance) = details.clearance_required {
        lines.push(format!("Security Clearance Required: {}", clearance));
    }

    lines.push(format!("\nDescription:\n{}", details.description));

    if !details.requirements.is_empty() {
        lines.push(format!(
            "\nRequirements:\n- {}",
            details.requirements.join("\n- ")
        ));
    }

    if !details.skills_match.is_empty() {
        lines.push(format!(
            "\nMatching Skills: {}",
            details.skills_match.join(", ")
        ));
    }

    lines.join("\n")
}

fn format_recommendations(jobs: &[Job]) -> String {
    if jobs.is_empty() {
        return "No job recommendations available yet. Please complete your profile and upload your DD-214 for personalized recommendations.".to_string();
    }

    let mut lines = vec!["Recommended Jobs for You:".to_string()];

    for (i, job) in jobs.iter().enumerate() {
        let location_str = if job.remote {
            "Remote".to_string()
        } else {
            job.location.clone()
        };
        lines.push(format!(
            "\n{}. {} at {} ({})",
            i + 1,
            job.title,
            job.company,
            location_str
        ));
        lines.push(format!("   ID: {}", job.id));
        if let Some(ref match_score) = job.match_score {
            lines.push(format!("   Match: {:.0}%", match_score * 100.0));
        }
    }

    lines.join("\n")
}

// Data types
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Job {
    id: String,
    title: String,
    company: String,
    location: String,
    remote: bool,
    salary_range: Option<String>,
    veteran_friendly: bool,
    match_score: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct JobDetails {
    id: String,
    title: String,
    company: String,
    location: String,
    remote: bool,
    salary_range: Option<String>,
    veteran_friendly: bool,
    clearance_required: Option<String>,
    description: String,
    requirements: Vec<String>,
    skills_match: Vec<String>,
}
