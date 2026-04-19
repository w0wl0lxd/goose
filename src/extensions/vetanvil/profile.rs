//! Profile service MCP extension

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::agent::ToolDescription;
use crate::config::Config;
use crate::error::{Error, Result};
use crate::extensions::Extension;
use crate::messaging::{ToolCall, ToolResult};

/// MCP extension for profile operations
pub struct ProfileExtension {
    config: Arc<Config>,
    client: reqwest::Client,
}

impl ProfileExtension {
    /// Create a new profile extension
    pub async fn new(config: Arc<Config>) -> Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| Error::extension(format!("Failed to create HTTP client: {e}")))?;

        Ok(Self { config, client })
    }

    /// Get the profile service URL
    fn service_url(&self) -> String {
        self.config.extensions.vetanvil.profile_service_url.clone()
    }

    /// Get user profile
    async fn get_profile(&self) -> Result<Profile> {
        let url = format!("{}/api/profile", self.service_url());

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| Error::network(format!("Failed to get profile: {e}")))?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(Error::network(format!(
                "Profile service error {}: {}",
                status, text
            )));
        }

        let profile: Profile = response
            .json()
            .await
            .map_err(|e| Error::network(format!("Failed to decode JSON response: {e}")))?;

        Ok(profile)
    }

    /// Add a skill to the profile
    async fn add_skill(&self, skill: &str, proficiency: Option<&str>) -> Result<()> {
        let url = format!("{}/api/profile/skills", self.service_url());

        let body = serde_json::json!({
            "skill": skill,
            "proficiency": proficiency.unwrap_or("intermediate"),
        });

        let response = self
            .client
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|e| Error::network(format!("Failed to add skill: {e}")))?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(Error::network(format!(
                "Profile service error {}: {}",
                status, text
            )));
        }

        Ok(())
    }

    /// Get skills gap analysis
    async fn get_skills_gap(&self, target_job: &str) -> Result<SkillsGap> {
        let url = format!(
            "{}/api/profile/skills-gap?target={}",
            self.service_url(),
            target_job
        );

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| Error::network(format!("Failed to get skills gap: {e}")))?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(Error::network(format!(
                "Profile service error {}: {}",
                status, text
            )));
        }

        let gap: SkillsGap = response
            .json()
            .await
            .map_err(|e| Error::network(format!("Failed to decode JSON response: {e}")))?;

        Ok(gap)
    }

    /// Get career recommendations
    async fn get_career_recommendations(&self) -> Result<Vec<CareerRecommendation>> {
        let url = format!("{}/api/profile/career-recommendations", self.service_url());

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
                "Profile service error {}: {}",
                status, text
            )));
        }

        let recommendations: Vec<CareerRecommendation> = response
            .json()
            .await
            .map_err(|e| Error::network(format!("Failed to decode JSON response: {e}")))?;

        Ok(recommendations)
    }
}

#[async_trait]
impl Extension for ProfileExtension {
    fn name(&self) -> &str {
        "vetanvil-profile"
    }

    fn can_handle(&self, tool_name: &str) -> bool {
        matches!(
            tool_name,
            "get_profile" | "add_skill" | "get_skills_gap" | "get_career_recommendations"
        )
    }

    async fn execute(&self, call: &ToolCall) -> Result<ToolResult> {
        match call.name.as_str() {
            "get_profile" => match self.get_profile().await {
                Ok(profile) => {
                    let content = format_profile(&profile);
                    Ok(super::success_result(&call.id, content))
                }
                Err(e) => Ok(super::error_result(&call.id, e.to_string())),
            },
            "add_skill" => {
                let skill = call
                    .arguments
                    .get("skill")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let proficiency = call.arguments.get("proficiency").and_then(|v| v.as_str());

                match self.add_skill(skill, proficiency).await {
                    Ok(_) => Ok(super::success_result(
                        &call.id,
                        format!("Added skill: {}", skill),
                    )),
                    Err(e) => Ok(super::error_result(&call.id, e.to_string())),
                }
            }
            "get_skills_gap" => {
                let target_job = call
                    .arguments
                    .get("target_job")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");

                match self.get_skills_gap(target_job).await {
                    Ok(gap) => {
                        let content = format_skills_gap(&gap);
                        Ok(super::success_result(&call.id, content))
                    }
                    Err(e) => Ok(super::error_result(&call.id, e.to_string())),
                }
            }
            "get_career_recommendations" => match self.get_career_recommendations().await {
                Ok(recommendations) => {
                    let content = format_recommendations(&recommendations);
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
                name: "get_profile".to_string(),
                description: "Get the user's profile information including skills, experience, and military background".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {}
                }),
            },
            ToolDescription {
                name: "add_skill".to_string(),
                description: "Add a skill to the user's profile".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "skill": {
                            "type": "string",
                            "description": "Name of the skill to add",
                        },
                        "proficiency": {
                            "type": "string",
                            "description": "Proficiency level (beginner, intermediate, advanced, expert)",
                            "enum": ["beginner", "intermediate", "advanced", "expert"]
                        }
                    },
                    "required": ["skill"]
                }),
            },
            ToolDescription {
                name: "get_skills_gap".to_string(),
                description: "Analyze the gap between current skills and requirements for a target job".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "target_job": {
                            "type": "string",
                            "description": "Title or description of the target job",
                        }
                    },
                    "required": ["target_job"]
                }),
            },
            ToolDescription {
                name: "get_career_recommendations".to_string(),
                description: "Get personalized career path recommendations based on profile and documents".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {}
                }),
            },
        ])
    }
}

// Formatting helpers
fn format_profile(profile: &Profile) -> String {
    let mut lines = vec!["User Profile:".to_string()];

    if let Some(ref name) = profile.name {
        lines.push(format!("Name: {}", name));
    }

    if let Some(ref mos) = profile.mos_code {
        lines.push(format!("MOS: {}", mos));
    }

    if let Some(ref branch) = profile.military_branch {
        lines.push(format!("Branch: {}", branch));
    }

    if !profile.skills.is_empty() {
        lines.push(format!("\nSkills: {}", profile.skills.join(", ")));
    }

    if let Some(ref clearance) = profile.clearance_level {
        lines.push(format!("\nClearance: {}", clearance));
    }

    lines.join("\n")
}

fn format_skills_gap(gap: &SkillsGap) -> String {
    let mut lines = vec![format!("Skills Gap Analysis for: {}", gap.target_job)];

    if !gap.matched_skills.is_empty() {
        lines.push(format!(
            "\nMatched skills: {}",
            gap.matched_skills.join(", ")
        ));
    }

    if !gap.missing_skills.is_empty() {
        lines.push(format!(
            "\nSkills to develop: {}",
            gap.missing_skills.join(", ")
        ));
    }

    if !gap.recommendations.is_empty() {
        lines.push(format!(
            "\nRecommendations: {}",
            gap.recommendations.join("; ")
        ));
    }

    lines.join("\n")
}

fn format_recommendations(recs: &[CareerRecommendation]) -> String {
    if recs.is_empty() {
        return "No career recommendations available yet. Please upload your DD-214 and resume for personalized recommendations.".to_string();
    }

    let mut lines = vec!["Career Recommendations:".to_string()];

    for (i, rec) in recs.iter().enumerate() {
        lines.push(format!("\n{}. {}", i + 1, rec.title));
        lines.push(format!("   Match: {:.0}%", rec.match_percentage * 100.0));
        lines.push(format!("   {}", rec.description));
        if let Some(ref salary) = rec.salary_range {
            lines.push(format!("   Salary range: {}", salary));
        }
    }

    lines.join("\n")
}

// Data types
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Profile {
    name: Option<String>,
    mos_code: Option<String>,
    military_branch: Option<String>,
    skills: Vec<String>,
    clearance_level: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SkillsGap {
    target_job: String,
    matched_skills: Vec<String>,
    missing_skills: Vec<String>,
    recommendations: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CareerRecommendation {
    title: String,
    match_percentage: f64,
    description: String,
    salary_range: Option<String>,
}
