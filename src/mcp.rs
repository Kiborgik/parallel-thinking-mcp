use std::sync::Arc;

use axum::http::header::USER_AGENT;
use axum::http::request::Parts;
use rmcp::handler::server::common::schema_for_input;
use rmcp::handler::server::tool::Extension;
use rmcp::model::{
    CallToolResult, ContentBlock, Implementation, JsonObject, PromptMessage, Role,
    ServerCapabilities, ServerConfig,
};
use rmcp::{
    ErrorData, ServerHandler, prompt, prompt_handler, prompt_router, tool, tool_handler,
    tool_router,
};
use schemars::JsonSchema;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;

use crate::input::{ConcludeInput, Item, StartInput, View};
use crate::model::{Kind, wire};
use crate::rules::{self, fill};
use crate::service::{Answer, Service};

#[derive(Clone)]
pub struct McpServer {
    service: Arc<Service>,
}

impl McpServer {
    pub fn new(service: Arc<Service>) -> Self {
        Self { service }
    }

    fn answer<T: DeserializeOwned>(
        &self,
        arguments: JsonObject,
        handle: impl FnOnce(&Service, T) -> Answer,
    ) -> Answer {
        match serde_path_to_error::deserialize(Value::Object(arguments)) {
            Ok(input) => handle(&self.service, input),
            Err(error) => self.service.refuse(&crate::engine::Refusal::new(
                rules::RefusalCode::BadParameters,
                &[error.path().to_string(), error.inner().to_string()],
            )),
        }
    }

    fn dispatch<T: DeserializeOwned>(
        &self,
        arguments: JsonObject,
        handle: impl FnOnce(&Service, T) -> Answer,
    ) -> ToolResult {
        reply(self.answer(arguments, handle))
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddArgs {
    #[serde(default)]
    #[schemars(description = rules::schema::PREFLIGHT)]
    pub preflight: bool,
    #[schemars(required, description = rules::LIVE_HANDLE)]
    pub session: Option<String>,
    #[schemars(with = "Vec<Item>")]
    pub items: Vec<Value>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SessionArgs {
    #[schemars(required, description = rules::LIVE_HANDLE)]
    pub session: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShowArgs {
    #[schemars(required, description = rules::LIVE_HANDLE)]
    pub session: Option<String>,
    #[serde(default)]
    pub view: View,
    #[schemars(description = rules::schema::BRANCH_VIEW)]
    pub branch: Option<String>,
}

type ToolResult = Result<CallToolResult, ErrorData>;

fn reply(answer: Answer) -> ToolResult {
    let content = vec![ContentBlock::text(answer.text)];
    Ok(if answer.refused.is_some() {
        CallToolResult::error(content)
    } else {
        CallToolResult::success(content)
    })
}

fn structured(answer: Answer) -> ToolResult {
    let handle = answer.session.clone().filter(|_| answer.refused.is_none());
    let text = answer.text.clone();
    let mut result = reply(answer)?;
    result.structured_content = handle.map(|session| {
        Value::Object(JsonObject::from_iter([
            (
                rules::STRUCTURED_SESSION.to_string(),
                Value::String(session),
            ),
            (rules::STRUCTURED_TEXT.to_string(), Value::String(text)),
        ]))
    });
    Ok(result)
}

fn client(parts: &Parts) -> Option<String> {
    parts
        .headers
        .get(USER_AGENT)?
        .to_str()
        .ok()?
        .split(['/', ' '])
        .next()
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

fn opening(kind: Kind) -> Vec<PromptMessage> {
    let text = fill(rules::PROMPT_TEXT, &[wire(&kind)]);
    vec![PromptMessage::new(Role::User, ContentBlock::text(text))]
}

macro_rules! tools {
    ($($name:ident($args:ty) => $description:path, read_only = $read_only:literal, destructive = $destructive:literal,
        |$service:ident, $input:ident| $call:expr);* $(;)?) => {
        #[tool_router]
        impl McpServer {
            #[tool(
                description = rules::TOOL_START,
                input_schema = schema_for_input::<StartInput>().expect("valid start schema"),
                annotations(read_only_hint = false, destructive_hint = false, open_world_hint = false)
            )]
            async fn start(
                &self,
                arguments: JsonObject,
                Extension(parts): Extension<Parts>,
            ) -> ToolResult {
                structured(self.answer(arguments, |service, input| service.start(input, client(&parts))))
            }
            $(
                #[tool(
                    description = $description,
                    input_schema = schema_for_input::<$args>().expect("valid tool schema"),
                    annotations(read_only_hint = $read_only, destructive_hint = $destructive, open_world_hint = false)
                )]
                async fn $name(&self, arguments: JsonObject) -> ToolResult {
                    self.dispatch::<$args>(arguments, |$service, $input| $call)
                }
            )*
        }
    };
}

tools!(
    add(AddArgs) => rules::TOOL_ADD, read_only = false, destructive = false,
        |service, args| {
            let id = args.session.as_deref().unwrap_or_default();
            if args.preflight { service.preflight(id, args.items) } else { service.add(id, args.items) }
        };
    compare(SessionArgs) => rules::TOOL_COMPARE, read_only = false, destructive = false,
        |service, args| service.compare(args.session.as_deref().unwrap_or_default());
    conclude(ConcludeInput) => rules::TOOL_CONCLUDE, read_only = false, destructive = false,
        |service, args| service.conclude(&args.session.clone(), args);
    show(ShowArgs) => rules::TOOL_SHOW, read_only = true, destructive = false,
        |service, args| service.show(args.session.as_deref(), args.view, args.branch.as_deref());
    drop(SessionArgs) => rules::TOOL_DROP, read_only = false, destructive = true,
        |service, args| service.drop_session(args.session.as_deref().unwrap_or_default());
);

macro_rules! prompts {
    ($($name:ident => $kind:path, $description:path);* $(;)?) => {
        #[prompt_router]
        impl McpServer {
            $(
                #[prompt(description = $description)]
                async fn $name(&self) -> Result<Vec<PromptMessage>, ErrorData> {
                    Ok(opening($kind))
                }
            )*
        }
    };
}

prompts!(
    decide => Kind::Decision, rules::PROMPT_DECIDE;
    debug => Kind::Debug, rules::PROMPT_DEBUG;
    findings => Kind::Findings, rules::PROMPT_FINDINGS;
    review => Kind::Review, rules::PROMPT_REVIEW;
);

#[tool_handler]
#[prompt_handler]
impl ServerHandler for McpServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_prompts()
                .build(),
        )
        .with_server_info(Implementation::new(
            rules::SERVER_NAME,
            env!("CARGO_PKG_VERSION"),
        ))
        .with_instructions(rules::INSTRUCTIONS)
    }
}
