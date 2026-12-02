use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Model {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub credits: String,
    #[serde(default)]
    pub supports_tool_call: bool,
    #[serde(default)]
    pub supports_images: bool,
    #[serde(default)]
    pub max_input_tokens: u64,
}

pub fn parse_models(text: &str) -> Vec<Model> {
    let value: serde_json::Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let data = value
        .get("data")
        .and_then(|data| data.get("data"))
        .or_else(|| value.get("data"));
    let Some(data) = data else {
        return Vec::new();
    };
    let mut models = Vec::new();
    if let Some(arr) = data.get("models").and_then(|models| models.as_array()) {
        for item in arr {
            let Some(id) = item.get("id").and_then(|id| id.as_str()) else {
                continue;
            };
            models.push(Model {
                id: id.to_string(),
                name: item
                    .get("name")
                    .and_then(|name| name.as_str())
                    .unwrap_or(id)
                    .to_string(),
                credits: item
                    .get("credits")
                    .and_then(|credits| credits.as_str())
                    .unwrap_or("")
                    .to_string(),
                supports_tool_call: item
                    .get("supportsToolCall")
                    .and_then(|flag| flag.as_bool())
                    .unwrap_or(false),
                supports_images: item
                    .get("supportsImages")
                    .and_then(|flag| flag.as_bool())
                    .unwrap_or(false),
                max_input_tokens: item
                    .get("maxInputTokens")
                    .and_then(|num| num.as_u64())
                    .unwrap_or(0),
            });
        }
    }
    models
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_are_parsed_from_a_list() {
        let text = r#"{"data":{"models":[{"id":"deepseek-v4.1-flash","name":"DeepSeek","credits":"x0.00","supportsToolCall":true,"maxInputTokens":200000}]}}"#;
        let models = parse_models(text);
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "deepseek-v4.1-flash");
        assert!(models[0].supports_tool_call);
    }
}
