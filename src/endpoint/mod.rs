pub(crate) mod client_holder;
pub(crate) mod manager;
pub(crate) mod registry;

pub use manager::EndpointManager;

use crate::config::{EndpointConfig, EndpointKindConfig};
use crate::endpoint::client_holder::ClientHolder;
use crate::endpoint::registry::EndpointType;
use crate::error::{ProxyError, Result};
use crate::mcp::McpClient;
use axum::Router;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::TokioChildProcess;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use std::sync::Arc;
use tokio::process::Command;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info};

#[derive(Clone)]
enum EndpointTransport {
    Local {
        command: String,
        args: Vec<String>,
        env: std::collections::HashMap<String, String>,
    },
    Remote {
        url: String,
        auth_header: Option<String>,
    },
}

/// Unified endpoint runtime with transport-specific initialization.
#[derive(Clone)]
pub(crate) struct Endpoint {
    name: String,
    transport: EndpointTransport,
    client_holder: ClientHolder,
}

pub(crate) trait HttpTransportAdapter {
    fn attach_http_route<S>(
        &self,
        router: Router<S>,
        path: &str,
        ct: CancellationToken,
    ) -> Result<Router<S>>
    where
        S: Clone + Send + Sync + 'static;
}

impl Endpoint {
    pub(crate) fn from_config(config: &EndpointConfig) -> Result<Self> {
        let transport = match &config.endpoint_type {
            EndpointKindConfig::Local { command, args, env } => EndpointTransport::Local {
                command: command.clone(),
                args: args.clone(),
                env: env.clone(),
            },
            EndpointKindConfig::Remote { url } => EndpointTransport::Remote {
                url: url.clone(),
                auth_header: config.auth_header.clone(),
            },
        };

        Ok(Self {
            name: config.name.clone(),
            transport,
            client_holder: ClientHolder::new(config.name.clone()),
        })
    }

    pub(crate) fn endpoint_type(&self) -> EndpointType {
        match self.transport {
            EndpointTransport::Local { .. } => EndpointType::Local,
            EndpointTransport::Remote { .. } => EndpointType::Remote,
        }
    }

    pub(crate) async fn start(&mut self) -> Result<()> {
        match &self.transport {
            EndpointTransport::Local { command, args, env } => {
                info!("Starting local MCP endpoint: {}", self.name);
                debug!("Command: {} {}", command, args.join(" "));

                let mut cmd = Command::new(command);
                cmd.args(args).envs(env);

                let transport = TokioChildProcess::new(cmd).map_err(|e| {
                    error!("Failed to create TokioChildProcess: {}", e);
                    ProxyError::server_start_failed(&self.name, e)
                })?;

                let client = self.client_holder.get();
                client.init_with_transport(transport).await?;

                info!("Successfully started local MCP endpoint: {}", self.name);
                Ok(())
            }
            EndpointTransport::Remote { url, auth_header } => {
                info!("Starting remote MCP endpoint: {} at {}", self.name, url);

                let config = StreamableHttpClientTransportConfig {
                    auth_header: auth_header.clone(),
                    uri: url.clone().into(),
                    ..Default::default()
                };
                let transport = StreamableHttpClientTransport::from_config(config);

                let client = self.client_holder.get();
                client.init_with_streamable(transport, url.as_str()).await?;

                info!("Successfully started remote MCP endpoint: {}", self.name);
                Ok(())
            }
        }
    }

    pub(crate) async fn stop(&mut self) -> Result<()> {
        info!("Stopping MCP endpoint: {}", self.name);

        let client = self.client_holder.get();
        client.stop().await?;

        info!("Successfully stopped MCP endpoint: {}", self.name);
        Ok(())
    }

    pub(crate) async fn get_or_create_client(&self) -> Result<Arc<McpClient>> {
        let client = self.client_holder.get();
        if client.is_running().await {
            return Ok(client);
        }

        match &self.transport {
            EndpointTransport::Local { .. } => {
                Err(ProxyError::server_not_running(self.name.clone()))
            }
            EndpointTransport::Remote { url, auth_header } => {
                info!(
                    "Creating new HTTP client for remote endpoint: {}",
                    self.name
                );
                let config = StreamableHttpClientTransportConfig {
                    auth_header: auth_header.clone(),
                    uri: url.clone().into(),
                    ..Default::default()
                };
                let transport = StreamableHttpClientTransport::from_config(config);
                client.init_with_streamable(transport, url.as_str()).await?;
                Ok(client)
            }
        }
    }
}

impl HttpTransportAdapter for Endpoint {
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
            "Setting up SSE bridge for endpoint {} at /mcp/{}",
            self.name, path
        );

        let client = self.client_holder.get();
        let sse_service =
            crate::api::mcp_sse_service::create_sse_service(client, self.name.clone(), ct);

        Ok(router.nest_service(&format!("/mcp/{}", path), sse_service))
    }
}
