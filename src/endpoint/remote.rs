use crate::config::EndpointConfig;
use crate::endpoint::HttpTransportAdapter;
use crate::endpoint::client_holder::ClientHolder;
use crate::error::{ProxyError, Result};
use crate::mcp::McpClient;
use axum::Router;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use tracing::info;

/// Represents a remote MCP endpoint accessed via HTTP/SSE
#[derive(Clone)]
pub(crate) struct RemoteEndpoint {
    pub(crate) name: String,
    pub(crate) url: String,
    pub(crate) auth_header: Option<String>,
    client_holder: ClientHolder,
}

impl RemoteEndpoint {
    pub(crate) fn new(name: String, url: String, auth_header: Option<String>) -> Self {
        let client_holder = ClientHolder::new(name.clone());
        Self {
            name,
            url,
            auth_header,
            client_holder,
        }
    }

    pub(crate) fn from_config(config: &EndpointConfig) -> Result<Self> {
        match &config.endpoint_type {
            crate::config::EndpointKindConfig::Remote { url } => {
                info!("Configured remote MCP endpoint: {} at {}", config.name, url);
                Ok(Self::new(
                    config.name.clone(),
                    url.clone(),
                    config.auth_header.clone(),
                ))
            }
            _ => Err(ProxyError::config("Expected remote endpoint configuration")),
        }
    }
}

impl RemoteEndpoint {
    pub(crate) async fn start(&mut self) -> Result<()> {
        info!(
            "Starting remote MCP endpoint: {} at {}",
            self.name, self.url
        );

        let client = self.client_holder.get();
        let config = StreamableHttpClientTransportConfig {
            auth_header: self.auth_header.clone(),
            uri: self.url.clone().into(),
            ..Default::default()
        };
        let transport = StreamableHttpClientTransport::from_config(config);

        client
            .init_with_streamable(transport, self.url.as_str())
            .await?;

        info!("Successfully started remote MCP endpoint: {}", self.name);
        Ok(())
    }

    pub(crate) async fn stop(&mut self) -> Result<()> {
        info!("Stopping remote MCP endpoint: {}", self.name);

        let client = self.client_holder.get();
        client.stop().await?;

        info!("Successfully stopped remote MCP endpoint: {}", self.name);
        Ok(())
    }

    pub(crate) async fn get_or_create_client(&self) -> Result<Arc<McpClient>> {
        let client = self.client_holder.get();
        if !client.is_running().await {
            info!(
                "Creating new HTTP client for remote endpoint: {}",
                self.name
            );
            let config = StreamableHttpClientTransportConfig {
                auth_header: self.auth_header.clone(),
                uri: self.url.clone().into(),
                ..Default::default()
            };
            let transport = StreamableHttpClientTransport::from_config(config);
            client
                .init_with_streamable(transport, self.url.as_str())
                .await?;
        }

        Ok(client)
    }
}

impl HttpTransportAdapter for RemoteEndpoint {
    fn attach_http_route<S>(
        &self,
        router: Router<S>,
        path: &str,
        ct: CancellationToken,
    ) -> Result<Router<S>>
    where
        S: Clone + Send + Sync + 'static,
    {
        info!(
            "Setting up SSE bridge for remote endpoint {} at /mcp/{}",
            self.name, path
        );

        let client = self.client_holder.get();
        let sse_service =
            crate::api::mcp_sse_service::create_sse_service(client, self.name.clone(), ct);

        Ok(router.nest_service(&format!("/mcp/{}", path), sse_service))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::EndpointKindConfig;

    #[test]
    fn test_create_remote_endpoint() {
        let config = EndpointConfig {
            name: "test-remote".to_string(),
            endpoint_type: EndpointKindConfig::Remote {
                url: "https://example.com".to_string(),
            },
            tools: None,
        };

        let endpoint = RemoteEndpoint::from_config(&config).unwrap();
        assert_eq!(endpoint.name, "test-remote");
        assert_eq!(endpoint.url, "https://example.com");
    }

    #[test]
    fn test_from_config_with_local_config_fails() {
        let config = EndpointConfig {
            name: "test-local".to_string(),
            endpoint_type: EndpointKindConfig::Local {
                command: "echo".to_string(),
                args: vec![],
                env: Default::default(),
                auto_start: false,
            },
            tools: None,
        };

        let result = RemoteEndpoint::from_config(&config);
        assert!(result.is_err());
    }
}
