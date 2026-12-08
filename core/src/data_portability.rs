// Copyright 2026 HYChang
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::google::GooglePlace;

pub const MAPS_STARRED_PLACES_RESOURCE: &str = "maps.starred_places";
pub const SAVED_COLLECTIONS_RESOURCE: &str = "saved.collections";

pub const MAPS_STARRED_PLACES_SCOPE: &str =
    "https://www.googleapis.com/auth/dataportability.maps.starred_places";
pub const SAVED_COLLECTIONS_SCOPE: &str =
    "https://www.googleapis.com/auth/dataportability.saved.collections";

pub const DEFAULT_SAVED_PLACES_RESOURCES: &[&str] =
    &[MAPS_STARRED_PLACES_RESOURCE, SAVED_COLLECTIONS_RESOURCE];

const DEFAULT_BASE_URL: &str = "https://dataportability.googleapis.com";

#[derive(Debug, Clone)]
pub struct DataPortabilityClient {
    client: reqwest::Client,
    base_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InitiateArchiveRequest {
    pub resources: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_time: Option<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InitiateArchiveResponse {
    pub archive_job_id: String,
    pub access_type: Option<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ArchiveState {
    StateUnspecified,
    InProgress,
    Complete,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PortabilityArchiveState {
    pub state: ArchiveState,
    #[serde(default)]
    pub urls: Vec<String>,
    pub name: Option<String>,
    pub start_time: Option<String>,
    pub export_time: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadedArchiveFile {
    pub url: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedDataPortabilityPlaces {
    pub places: Vec<GooglePlace>,
    pub skipped_files: Vec<String>,
}

impl DataPortabilityClient {
    pub fn new() -> Self {
        Self::with_base_url(DEFAULT_BASE_URL)
    }

    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        Self {
            client: reqwest::Client::new(),
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }

    pub async fn initiate_saved_places_archive(
        &self,
        access_token: &str,
    ) -> Result<InitiateArchiveResponse, AppError> {
        self.initiate_archive(access_token, DEFAULT_SAVED_PLACES_RESOURCES, None, None)
            .await
    }

    pub async fn initiate_archive(
        &self,
        access_token: &str,
        resources: &[&str],
        start_time: Option<String>,
        end_time: Option<String>,
    ) -> Result<InitiateArchiveResponse, AppError> {
        if resources.is_empty() {
            return Err(AppError::Config(
                "at least one Data Portability resource is required".into(),
            ));
        }

        let request = InitiateArchiveRequest {
            resources: resources
                .iter()
                .map(|resource| resource.to_string())
                .collect(),
            start_time,
            end_time,
        };
        let url = format!("{}/v1/portabilityArchive:initiate", self.base_url);
        let response = self
            .client
            .post(url)
            .bearer_auth(access_token)
            .json(&request)
            .send()
            .await?;

        parse_json_response(response, "Data Portability archive initiate").await
    }

    pub async fn get_archive_state(
        &self,
        access_token: &str,
        archive_job_id: &str,
    ) -> Result<PortabilityArchiveState, AppError> {
        let archive_job_id = archive_job_id.trim_start_matches("archiveJobs/");
        let url = format!(
            "{}/v1/archiveJobs/{}/portabilityArchiveState",
            self.base_url, archive_job_id
        );
        let response = self
            .client
            .get(url)
            .bearer_auth(access_token)
            .send()
            .await?;

        parse_json_response(response, "Data Portability archive state").await
    }

    pub async fn download_archive_files(
        &self,
        state: &PortabilityArchiveState,
    ) -> Result<Vec<DownloadedArchiveFile>, AppError> {
        if state.state != ArchiveState::Complete {
            return Err(AppError::Config(format!(
                "archive is not complete: {:?}",
                state.state
            )));
        }

        let mut files = Vec::new();
        for url in &state.urls {
            let response = self.client.get(url).send().await?;
            let status = response.status();
            let bytes = response.bytes().await?;
            if !status.is_success() {
                return Err(AppError::Http(format!(
                    "Data Portability archive download returned {status}"
                )));
            }
            files.push(DownloadedArchiveFile {
                url: url.clone(),
                bytes: bytes.to_vec(),
            });
        }

        Ok(files)
    }
}

impl Default for DataPortabilityClient {
    fn default() -> Self {
        Self::new()
    }
}

async fn parse_json_response<T: for<'de> Deserialize<'de>>(
    response: reqwest::Response,
    context: &str,
) -> Result<T, AppError> {
    let status = response.status();
    let body = response.text().await?;
    if !status.is_success() {
        return Err(AppError::Http(format!(
            "{} returned {}: {}",
            context, status, body
        )));
    }

    Ok(serde_json::from_str(&body)?)
}
