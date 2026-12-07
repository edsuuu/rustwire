//! What actions receive besides their component: `Ctx` and `Args`.

use std::any::{Any, type_name};
use std::sync::Arc;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::{Error, Errors, Result};

/// Um evento disparado, como é enviado ao navegador.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Dispatch {
    /// Nome do evento.
    pub event: String,
    /// Argumentos dos ouvintes.
    pub args: Value,
    /// `None` = todos os ouvintes, `"self"`, ou o nome de um componente.
    pub to: Option<String>,
}

/// O que uma action, um hook ou o `mount` podem fazer além de mudar o estado do componente.
pub struct Ctx {
    pub(crate) id: String,
    pub(crate) host_request: Arc<dyn Any + Send + Sync>,
    pub(crate) errors: Errors,
    pub(crate) dispatches: Vec<Dispatch>,
    pub(crate) redirect: Option<String>,
    pub(crate) skip_render: bool,
}

impl Ctx {
    pub(crate) fn new(id: String, host_request: Arc<dyn Any + Send + Sync>, errors: Errors) -> Self {
        Self { id, host_request, errors, dispatches: Vec::new(), redirect: None, skip_render: false }
    }

    /// A context with no request, for unit tests of macro output.
    #[doc(hidden)]
    pub fn detached() -> Self {
        Self::new(String::new(), Arc::new(()), Errors::new())
    }

    /// O id do componente.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// A requisição do adaptador: `http::request::Parts` no axum, `laravel::http::Request` no laravel.
    ///
    /// # Panics
    ///
    /// Quando `T` não é o tipo que o adaptador guarda.
    pub fn host<T: Any>(&self) -> &T {
        self.host_request
            .downcast_ref()
            .unwrap_or_else(|| panic!("`cx.host::<{}>()`: the host request is of another type", type_name::<T>()))
    }

    /// Envia `event` a todos os ouvintes da página.
    pub fn dispatch(&mut self, event: &str, args: impl Serialize) {
        self.push(event, args, None);
    }

    /// Envia `event` aos ouvintes dos componentes chamados `component`.
    pub fn dispatch_to(&mut self, component: &str, event: &str, args: impl Serialize) {
        self.push(event, args, Some(component));
    }

    /// Envia `event` só para este componente.
    pub fn dispatch_self(&mut self, event: &str, args: impl Serialize) {
        self.push(event, args, Some("self"));
    }

    fn push(&mut self, event: &str, args: impl Serialize, to: Option<&str>) {
        let args = match serde_json::to_value(args) {
            Ok(Value::Null) | Err(_) => json!([]),
            Ok(args) => args,
        };
        self.dispatches.push(Dispatch { event: event.to_owned(), args, to: to.map(str::to_owned) });
    }

    /// Leva o navegador para `url`.
    pub fn redirect(&mut self, url: impl Into<String>) {
        self.redirect = Some(url.into());
    }

    /// Deixa o DOM como está depois desta requisição.
    pub fn skip_render(&mut self) {
        self.skip_render = true;
    }

    /// Acrescenta uma mensagem aos erros de `field`.
    pub fn add_error(&mut self, field: &str, message: impl Into<String>) {
        self.errors.entry(field.to_owned()).or_default().push(message.into());
    }

    /// Substitui todos os erros.
    pub fn set_errors(&mut self, errors: Errors) {
        self.errors = errors;
    }

    /// Remove todos os erros.
    pub fn clear_errors(&mut self) {
        self.errors.clear();
    }

    /// Os erros atuais.
    pub fn errors(&self) -> &Errors {
        &self.errors
    }

    /// Se há algum erro.
    pub fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }
}

/// Os parâmetros de uma chamada: posicionais (array JSON) ou nomeados (objeto JSON).
pub struct Args {
    positional: std::vec::IntoIter<Value>,
    named: Option<Map<String, Value>>,
}

impl Args {
    /// Envolve os argumentos JSON de uma chamada.
    pub fn new(args: Value) -> Self {
        let (positional, named) = match args {
            Value::Object(named) => (Vec::new(), Some(named)),
            Value::Array(positional) => (positional, None),
            Value::Null => (Vec::new(), None),
            other => (vec![other], None),
        };
        Self { positional: positional.into_iter(), named }
    }

    /// O próximo parâmetro posicional, ou o chamado `name`. Parâmetro ausente é `null`.
    ///
    /// # Errors
    ///
    /// Status 422 quando o valor não cabe em `T`.
    pub fn take<T: DeserializeOwned>(&mut self, name: &str) -> Result<T> {
        let value = match &mut self.named {
            Some(named) => named.remove(name),
            None => self.positional.next(),
        };
        lenient(value.unwrap_or(Value::Null))
            .map_err(|error| Error::http(422, format!("Invalid argument `{name}`: {error}")))
    }
}

/// Deserializes `value`; when that fails and `value` is a string, retries with [`coerce`].
/// Browsers send every input as a string, so `"5"` must fit an `i64` and `""` an `Option<i64>`.
pub(crate) fn lenient<T: DeserializeOwned>(value: Value) -> std::result::Result<T, serde_json::Error> {
    match serde_json::from_value(value.clone()) {
        Ok(parsed) => Ok(parsed),
        Err(error) => match coerce(&value) {
            Some(coerced) => serde_json::from_value(coerced).map_err(|_| error),
            None => Err(error),
        },
    }
}

/// What a string could have meant: `""` is null, `"5"` and `"1.5"` are numbers, `"true"`/`"false"` booleans.
pub(crate) fn coerce(value: &Value) -> Option<Value> {
    let text = value.as_str()?;
    if text.is_empty() {
        return Some(Value::Null);
    }
    if let Ok(integer) = text.parse::<i64>() {
        return Some(json!(integer));
    }
    if let Ok(float) = text.parse::<f64>() {
        return serde_json::Number::from_f64(float).map(Value::Number);
    }
    text.parse::<bool>().ok().map(Value::Bool)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_are_taken_in_order_or_by_name_and_coerced() {
        let mut args = Args::new(json!(["5", ""]));
        assert_eq!(args.take::<i64>("a").unwrap(), 5);
        assert_eq!(args.take::<Option<i64>>("b").unwrap(), None);
        assert_eq!(args.take::<String>("c").unwrap_err().status, 422);
        assert!(Args::new(json!({ "on": "true" })).take::<bool>("on").unwrap());
    }

    #[test]
    fn dispatch_and_errors() {
        let mut cx = Ctx::detached();
        cx.dispatch("a", ());
        cx.dispatch_self("b", (1,));
        assert_eq!(cx.dispatches[0].args, json!([]));
        assert_eq!(cx.dispatches[1].to.as_deref(), Some("self"));
        cx.add_error("f", "x");
        assert!(cx.has_errors());
    }
}
