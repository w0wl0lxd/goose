//! Document service MCP extension

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::agent::ToolDescription;
use crate::config::Config;
use crate::error::{Error, Result};
use crate::extensions::{Extension, vetanvil::VetanvilExtension};
use crate::messaging::{ToolCall, ToolResult};

/// MCP extension for document operations
pub struct DocumentsExtension {
    config: Arc<Config>,
    client: reqwest::Client,
}

impl DocumentsExtension {
    /// Create a new documents extension
    pub async fn new(config: Arc<Config>) -> Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| Error::extension(format!("Failed to create HTTP client: {e}")))?;

        Ok(Self { config, client })
    }

    /// Get the document service URL
    fn service_url(&self) -> String {
        self.config.extensions.vetanvil.document_service_url.clone()
    }

    /// List documents
    async fn list_documents(&self, limit: Option<u32>) -> Result<Vec<DocumentSummary>> {
        let limit = limit.unwrap_or(10);
        let url = format!("{}/documents?limit={}", self.service_url(), limit);

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| Error::network(format!("Failed to list documents: {e}")))?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(Error::network(format!(
                "Document service error {}: {}",
                status, text
            )));
        }

        let documents: Vec<DocumentSummary> = response
            .json()
            .await
            .map_err(|e| Error::network(format!("Failed to decode JSON response: {e}")))?;

        Ok(documents)
    }

    /// Search documents
    async fn search_documents(&self, query: &str) -> Result<Vec<SearchResult>> {
        let url = format!("{}/documents/search?q={}", self.service_url(), query);

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| Error::network(format!("Failed to search documents: {e}")))?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(Error::network(format!(
                "Document service error {}: {}",
                status, text
            )));
        }

        let results: Vec<SearchResult> = response
            .json()
            .await
            .map_err(|e| Error::network(format!("Failed to decode JSON response: {e}")))?;

        Ok(results)
    }

    /// Get document details
    async fn get_document(&self, doc_id: &str) -> Result<Document> {
        let url = format!("{}/documents/{}", self.service_url(), doc_id);

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| Error::network(format!("Failed to get document: {e}")))?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(Error::network(format!(
                "Document service error {}: {}",
                status, text
            )));
        }

        let document: Document = response
            .json()
            .await
            .map_err(|e| Error::network(format!("Failed to decode JSON response: {e}")))?;

        Ok(document)
    }

    /// Analyze document for skills/military experience
    async fn analyze_document(&self, doc_id: &str) -> Result<AnalysisResult> {
        let url = format!("{}/documents/{}/analyze", self.service_url(), doc_id);

        let response = self
            .client
            .post(&url)
            .send()
            .await
            .map_err(|e| Error::network(format!("Failed to analyze document: {e}")))?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(Error::network(format!(
                "Document service error {}: {}",
                status, text
            )));
        }

        let result: AnalysisResult = response
            .json()
            .await
            .map_err(|e| Error::network(format!("Failed to decode JSON response: {e}")))?;

        Ok(result)
    }
}

#[async_trait]
impl Extension for DocumentsExtension {
    fn name(&self) -> &str {
        "vetanvil-documents"
    }

    fn can_handle(&self, tool_name: &str) -> bool {
        matches!(
            tool_name,
            "list_documents" | "search_documents" | "get_document" | "analyze_document"
        )
    }

    async fn execute(&self, call: &ToolCall) -> Result<ToolResult> {
        match call.name.as_str() {
            "list_documents" => {
                let limit = call
                    .arguments
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32);

                match self.list_documents(limit).await {
                    Ok(docs) => {
                        let content = format_documents_list(&docs);
                        Ok(super::success_result(&call.id, content))
                    }
                    Err(e) => Ok(super::error_result(&call.id, e.to_string())),
                }
            }
            "search_documents" => {
                let query = call
                    .arguments
                    .get("query")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");

                match self.search_documents(query).await {
                    Ok(results) => {
                        let content = format_search_results(&results);
                        Ok(super::success_result(&call.id, content))
                    }
                    Err(e) => Ok(super::error_result(&call.id, e.to_string())),
                }
            }
            "get_document" => {
                let doc_id = call
                    .arguments
                    .get("doc_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");

                match self.get_document(doc_id).await {
                    Ok(doc) => {
                        let content = format_document(&doc);
                        Ok(super::success_result(&call.id, content))
                    }
                    Err(e) => Ok(super::error_result(&call.id, e.to_string())),
                }
            }
            "analyze_document" => {
                let doc_id = call
                    .arguments
                    .get("doc_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");

                match self.analyze_document(doc_id).await {
                    Ok(analysis) => {
                        let content = format_analysis(&analysis);
                        Ok(super::success_result(&call.id, content))
                    }
                    Err(e) => Ok(super::error_result(&call.id, e.to_string())),
                }
            }
            _ => Err(Error::Tool(format!("Unknown tool: {}", call.name))),
        }
    }

    async fn tool_descriptions(&self) -> Result<Vec<ToolDescription>> {
        Ok(vec![
            ToolDescription {
                name: "list_documents".to_string(),
                description: "List the user's uploaded documents".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "limit": {
                            "type": "integer",
                            "description": "Maximum number of documents to return (default: 10)",
                        }
                    }
                }),
            },
            ToolDescription {
                name: "search_documents".to_string(),
                description: "Search documents by content or name".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "query": {
                            "type": "string",
                            "description": "Search query to find documents",
                        }
                    },
                    "required": ["query"]
                }),
            },
            ToolDescription {
                name: "get_document".to_string(),
                description: "Get detailed information about a specific document".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "doc_id": {
                            "type": "string",
                            "description": "ID of the document to retrieve",
                        }
                    },
                    "required": ["doc_id"]
                }),
            },
            ToolDescription {
                name: "analyze_document".to_string(),
                description: "Analyze a document to extract skills, military experience, and career information".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "doc_id": {
                            "type": "string",
                            "description": "ID of the document to analyze",
                        }
                    },
                    "required": ["doc_id"]
                }),
            },
        ])
    }
}

// Formatting helpers
fn format_documents_list(docs: &[DocumentSummary]) -> String {
    if docs.is_empty() {
        return "No documents found.".to_string();
    }

    let mut lines = vec!["Found documents:".to_string()];
    for doc in docs {
        lines.push(format!(
            "- {} ({}): {} - Uploaded {}",
            doc.id, doc.doc_type, doc.name, doc.uploaded_at
        ));
    }
    lines.join("\n")
}

fn format_search_results(results: &[SearchResult]) -> String {
    if results.is_empty() {
        return "No documents found matching your search.".to_string();
    }

    let mut lines = vec![format!("Found {} matching documents:", results.len())];
    for result in results {
        lines.push(format!(
            "- {} (relevance: {:.0}%): {}",
            result.document_id,
            result.relevance_score * 100.0,
            result.snippet
        ));
    }
    lines.join("\n")
}

fn format_document(doc: &Document) -> String {
    format!(
        "Document: {}\nType: {}\nName: {}\nUploaded: {}\nStatus: {}\n\nContent preview:\n{}",
        doc.id, doc.doc_type, doc.name, doc.uploaded_at, doc.status, doc.content_preview
    )
}

fn format_analysis(analysis: &AnalysisResult) -> String {
    let mut lines = vec!["Document Analysis:".to_string()];

    if !analysis.skills.is_empty() {
        lines.push(format!(
            "\nSkills identified: {}",
            analysis.skills.join(", ")
        ));
    }

    if !analysis.military_experience.is_empty() {
        lines.push(format!(
            "\nMilitary experience: {}",
            analysis.military_experience.join("; ")
        ));
    }

    if let Some(ref mos) = analysis.mos_code {
        lines.push(format!("\nMOS Code: {}", mos));
    }

    if let Some(ref clearance) = analysis.clearance_level {
        lines.push(format!("Security Clearance: {}", clearance));
    }

    if !analysis.recommended_career_paths.is_empty() {
        lines.push(format!(
            "\nRecommended career paths: {}",
            analysis.recommended_career_paths.join(", ")
        ));
    }

    lines.join("\n")
}

// Data types
#[derive(Debug, Clone, Serialize, Deserialize)]
struct DocumentSummary {
    id: String,
    name: String,
    doc_type: String,
    uploaded_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SearchResult {
    document_id: String,
    relevance_score: f64,
    snippet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Document {
    id: String,
    name: String,
    doc_type: String,
    status: String,
    uploaded_at: String,
    content_preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AnalysisResult {
    skills: Vec<String>,
    military_experience: Vec<String>,
    mos_code: Option<String>,
    clearance_level: Option<String>,
    recommended_career_paths: Vec<String>,
}
