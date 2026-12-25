//! Redacción de secretos en textos de diagnóstico y registro.
//!
//! El registro de la app nunca debe revelar usuario, contraseña, tokens ni
//! credenciales del portal. Este módulo aplica dos capas:
//!
//! 1. Patrones conocidos: `usuario=...`, `password: ...`, JSON, formularios,
//!    `Authorization`, `user:pass@host`, parámetros de URL y contraseñas de
//!    consulta.
//! 2. Valores exactos de las credenciales activas, para cubrir mensajes que
//!    las incluyan sin una clave reconocible.
//!
//! No depende de la interfaz ni de Android: se prueba en la JVM y en Rust.

pub const PLACEHOLDER: &str = "[REDACTADO]";

/// Claves cuyo valor nunca debe aparecer en un diagnóstico.
///
/// Se ordenan de mayor a menor longitud para que `proxy-authorization` gane
/// antes que `authorization` y `access_token` antes que `token`.
const SENSITIVE_KEYS: &[&str] = &[
    "proxy-authorization",
    "set-cookie",
    "authorization",
    "refresh_token",
    "access_token",
    "contraseña",
    "contrasena",
    "credentials",
    "auth_pass",
    "auth_user",
    "api_key",
    "id_token",
    "passphrase",
    "session_id",
    "sessionid",
    "jsessionid",
    "phpsessid",
    "credential",
    "password",
    "passwd",
    "cookie",
    "secret",
    "apikey",
    "api-key",
    "token",
    "session",
    "username",
    "usuario",
    "clave",
    "creds",
    "pass",
    "user",
    "pwd",
    "auth",
];

/// Redactor con los valores sensibles de la sesión.
#[derive(Debug, Clone, Default)]
pub struct Redactor {
    /// Valores que se sustituyen en cualquier posición (contraseñas, tokens).
    exact: Vec<String>,
    /// Nombres de usuario: solo se sustituyen como palabra completa para no
    /// destruir palabras normales si el usuario es muy corto.
    identifiers: Vec<String>,
}

impl Redactor {
    /// Crea un redactor con secretos que se reemplazan en cualquier posición.
    pub fn new<'a>(secrets: impl IntoIterator<Item = &'a str>) -> Self {
        let mut exact: Vec<String> = secrets
            .into_iter()
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .collect();
        exact.sort_by(|left, right| right.len().cmp(&left.len()).then(left.cmp(right)));
        exact.dedup();
        Self {
            exact,
            identifiers: Vec::new(),
        }
    }

    /// Redactor listo para usuario y contraseña del portal.
    pub fn for_credentials(username: &str, password: &str) -> Self {
        let mut redactor = Self::new([password]);
        let username = username.trim();
        if !username.is_empty() {
            redactor.identifiers.push(username.to_owned());
        }
        redactor
    }

    /// Añade un nombre de usuario o identificador que solo se reemplaza
    /// cuando aparece como palabra completa.
    pub fn with_identifier(mut self, identifier: &str) -> Self {
        let identifier = identifier.trim();
        if !identifier.is_empty() {
            self.identifiers.push(identifier.to_owned());
        }
        self
    }

    /// Sanitiza un texto completo.
    pub fn sanitize(&self, text: &str) -> String {
        let patterned = redact_sensitive(text);
        let mut output = patterned;
        for secret in &self.exact {
            output = output.replace(secret, PLACEHOLDER);
        }
        for identifier in &self.identifiers {
            output = replace_identifier(&output, identifier, PLACEHOLDER);
        }
        output
    }
}

/// Sanitiza un texto usando solo patrones, sin credenciales concretas.
pub fn redact_sensitive(text: &str) -> String {
    let mut output = redact_url_userinfo(text);
    output = redact_bare_userinfo(&output);
    output = redact_auth_schemes(&output);
    output = redact_query_values(&output);
    redact_assignments(&output)
}

fn is_boundary_before(bytes: &[u8], index: usize) -> bool {
    index == 0 || !(bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_')
}

fn starts_with_ignore_ascii_case(bytes: &[u8], index: usize, needle: &str) -> bool {
    let needle = needle.as_bytes();
    bytes
        .get(index..index + needle.len())
        .is_some_and(|slice| slice.eq_ignore_ascii_case(needle))
}

fn redact_url_userinfo(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index..].starts_with(b"://") {
            output.extend_from_slice(b"://");
            index += 3;
            let authority_start = index;
            let mut end = authority_start;
            while end < bytes.len()
                && !matches!(
                    bytes[end],
                    b'/' | b'?' | b'#' | b' ' | b'\t' | b'\r' | b'\n' | b'"' | b'\'' | b'<' | b'>'
                )
            {
                end += 1;
            }
            if let Some(at) = bytes[authority_start..end]
                .iter()
                .position(|byte| *byte == b'@')
            {
                let at = authority_start + at;
                output.extend_from_slice(PLACEHOLDER.as_bytes());
                output.extend_from_slice(&bytes[at..end]);
                index = end;
            }
            continue;
        }
        output.push(bytes[index]);
        index += 1;
    }

    String::from_utf8(output).unwrap_or_else(|_| PLACEHOLDER.to_string())
}

fn is_userinfo_boundary(byte: u8) -> bool {
    byte.is_ascii_whitespace()
        || matches!(
            byte,
            b',' | b';'
                | b'('
                | b')'
                | b'['
                | b']'
                | b'{'
                | b'}'
                | b'"'
                | b'\''
                | b'<'
                | b'>'
                | b'/'
                | b'='
                | b'&'
                | b'?'
        )
}

/// Redacta `usuario:contraseña@host` sin esquema, típico de mensajes de error
/// de clientes HTTP.
fn redact_bare_userinfo(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut copied = 0;

    for at in bytes
        .iter()
        .enumerate()
        .filter_map(|(index, byte)| (*byte == b'@').then_some(index))
    {
        if at < copied {
            continue;
        }
        let mut start = at;
        while start > copied && !is_userinfo_boundary(bytes[start - 1]) {
            start -= 1;
        }
        let candidate = &bytes[start..at];
        let has_colon = candidate.contains(&b':');
        let already_redacted = candidate.starts_with(PLACEHOLDER.as_bytes())
            || candidate.contains(&b'[')
            || candidate.contains(&b']');
        if has_colon && !already_redacted {
            output.extend_from_slice(&bytes[copied..start]);
            output.extend_from_slice(PLACEHOLDER.as_bytes());
            copied = at;
        }
    }
    output.extend_from_slice(&bytes[copied..]);
    String::from_utf8(output).unwrap_or_else(|_| PLACEHOLDER.to_string())
}

fn is_credential_delimiter(byte: u8) -> bool {
    byte.is_ascii_whitespace()
        || matches!(
            byte,
            b'"' | b'\'' | b',' | b';' | b')' | b']' | b'}' | b'<' | b'>'
        )
}

fn redact_auth_schemes(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        let scheme = ["basic", "bearer"].into_iter().find(|scheme| {
            is_boundary_before(bytes, index) && starts_with_ignore_ascii_case(bytes, index, scheme)
        });

        let Some(scheme) = scheme else {
            output.push(bytes[index]);
            index += 1;
            continue;
        };

        let scheme_end = index + scheme.len();
        if scheme_end >= bytes.len() || !bytes[scheme_end].is_ascii_whitespace() {
            output.extend_from_slice(&bytes[index..scheme_end]);
            index = scheme_end;
            continue;
        }

        output.extend_from_slice(&bytes[index..=scheme_end]);
        let token_start = scheme_end + 1;
        if bytes[token_start..].starts_with(PLACEHOLDER.as_bytes()) {
            output.extend_from_slice(PLACEHOLDER.as_bytes());
            index = token_start + PLACEHOLDER.len();
            continue;
        }
        let mut token_end = token_start;
        while token_end < bytes.len() && !is_credential_delimiter(bytes[token_end]) {
            token_end += 1;
        }
        let token = &bytes[token_start..token_end];
        if token.is_empty() {
            output.extend_from_slice(token);
        } else {
            output.extend_from_slice(PLACEHOLDER.as_bytes());
        }
        index = token_end;
    }

    String::from_utf8(output).unwrap_or_else(|_| PLACEHOLDER.to_string())
}

fn is_query_end(byte: u8) -> bool {
    byte.is_ascii_whitespace() || matches!(byte, b'"' | b'\'' | b'#' | b')' | b']' | b'>' | b'<')
}

fn redact_query_values(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index] != b'?' {
            output.push(bytes[index]);
            index += 1;
            continue;
        }

        output.push(b'?');
        index += 1;
        while index < bytes.len() && !is_query_end(bytes[index]) {
            let segment_start = index;
            let mut cursor = segment_start;
            while cursor < bytes.len()
                && !is_query_end(bytes[cursor])
                && !matches!(bytes[cursor], b'&' | b';' | b'=')
            {
                cursor += 1;
            }

            if cursor < bytes.len() && bytes[cursor] == b'=' {
                output.extend_from_slice(&bytes[segment_start..=cursor]);
                let mut value_end = cursor + 1;
                while value_end < bytes.len()
                    && !is_query_end(bytes[value_end])
                    && !matches!(bytes[value_end], b'&' | b';')
                {
                    value_end += 1;
                }
                output.extend_from_slice(PLACEHOLDER.as_bytes());
                index = value_end;
            } else {
                output.extend_from_slice(&bytes[segment_start..cursor]);
                index = cursor;
            }

            if index < bytes.len() && matches!(bytes[index], b'&' | b';') {
                output.push(bytes[index]);
                index += 1;
            } else {
                break;
            }
        }
    }

    String::from_utf8(output).unwrap_or_else(|_| PLACEHOLDER.to_string())
}

fn is_assignment_separator(byte: u8) -> bool {
    matches!(byte, b'=' | b':')
}

fn is_assignment_value_end(byte: u8) -> bool {
    byte.is_ascii_whitespace()
        || matches!(
            byte,
            b'&' | b',' | b';' | b')' | b']' | b'}' | b'<' | b'>' | b'"' | b'\''
        )
}

fn redact_assignments(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;

    'outer: while index < bytes.len() {
        if !is_boundary_before(bytes, index) {
            output.push(bytes[index]);
            index += 1;
            continue;
        }

        for key in SENSITIVE_KEYS {
            if !starts_with_ignore_ascii_case(bytes, index, key) {
                continue;
            }
            let key_end = index + key.len();
            if key_end < bytes.len()
                && (bytes[key_end].is_ascii_alphanumeric() || bytes[key_end] == b'_')
            {
                continue;
            }

            let mut cursor = key_end;
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            // Clave entre comillas, como en JSON: `"password": "..."`.
            if cursor < bytes.len() && matches!(bytes[cursor], b'"' | b'\'') {
                cursor += 1;
                while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
            }
            if cursor >= bytes.len() || !is_assignment_separator(bytes[cursor]) {
                continue;
            }
            cursor += 1;
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }

            if cursor >= bytes.len() {
                output.extend_from_slice(&bytes[index..cursor]);
                index = cursor;
                continue 'outer;
            }

            let value_start = cursor;
            if matches!(bytes[value_start], b'"' | b'\'') {
                let quote = bytes[value_start];
                output.extend_from_slice(&bytes[index..=value_start]);
                let mut value_end = value_start + 1;
                while value_end < bytes.len() {
                    if bytes[value_end] == b'\\' && value_end + 1 < bytes.len() {
                        value_end += 2;
                        continue;
                    }
                    if bytes[value_end] == quote {
                        break;
                    }
                    value_end += 1;
                }
                output.extend_from_slice(PLACEHOLDER.as_bytes());
                if value_end < bytes.len() {
                    output.push(quote);
                    index = value_end + 1;
                } else {
                    index = bytes.len();
                }
                continue 'outer;
            }

            let mut value_end = value_start;
            if bytes[value_start..].starts_with(PLACEHOLDER.as_bytes()) {
                value_end = value_start + PLACEHOLDER.len();
                output.extend_from_slice(&bytes[index..value_start]);
                output.extend_from_slice(PLACEHOLDER.as_bytes());
                index = value_end;
                continue 'outer;
            }
            while value_end < bytes.len() && !is_assignment_value_end(bytes[value_end]) {
                value_end += 1;
            }
            output.extend_from_slice(&bytes[index..value_start]);
            if value_end > value_start {
                output.extend_from_slice(PLACEHOLDER.as_bytes());
            }
            index = value_end;
            continue 'outer;
        }

        output.push(bytes[index]);
        index += 1;
    }

    String::from_utf8(output).unwrap_or_else(|_| PLACEHOLDER.to_string())
}

fn replace_identifier(text: &str, identifier: &str, replacement: &str) -> String {
    if identifier.is_empty() {
        return text.to_owned();
    }
    let bytes = text.as_bytes();
    let needle = identifier.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index..].starts_with(needle)
            && is_boundary_before(bytes, index)
            && bytes
                .get(index + needle.len())
                .is_none_or(|next| !(next.is_ascii_alphanumeric() || *next == b'_'))
        {
            output.extend_from_slice(replacement.as_bytes());
            index += needle.len();
        } else {
            output.push(bytes[index]);
            index += 1;
        }
    }

    String::from_utf8(output).unwrap_or_else(|_| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacta_urls_autorizacion_y_campos() {
        let text = concat!(
            "POST http://alumno:s3cr3t@proxy.upr.edu.cu:8080/login?auth_user=alumno&auth_pass=s3cr3t&next=1\n",
            "Proxy-Authorization: Basic YWx1bW5vOnMzY3IzdA==\n",
            "Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.token\n",
            "password=hunter2 user=alumno\n",
            "{\"username\":\"alumno\",\"token\":\"abc123\",\"clave\":\"llave\"}\n",
            "conexión directa alumno:s3cr3t@10.2.1.80\n",
            "Set-Cookie: session=xyz; HttpOnly\n",
        );

        let output = redact_sensitive(text);

        for secret in [
            "s3cr3t", "alumno", "YWx1bW5v", "eyJhbGci", "hunter2", "abc123", "llave", "xyz",
        ] {
            assert!(!output.contains(secret), "quedó {secret} en:\n{output}");
        }
        assert!(output.contains("http://[REDACTADO]@proxy.upr.edu.cu:8080/login"));
        assert!(output.contains("?auth_user=[REDACTADO]&auth_pass=[REDACTADO]&next=[REDACTADO]"));
        assert!(output.contains("Proxy-Authorization: [REDACTADO]"));
        assert!(output.contains("Authorization: [REDACTADO]"));
        assert!(output.contains("\"username\":\"[REDACTADO]\""));
        assert!(output.contains("password=[REDACTADO] user=[REDACTADO]"));
        assert!(output.contains("conexión directa [REDACTADO]@10.2.1.80"));
    }

    #[test]
    fn conserva_mensajes_normales_sin_asignaciones() {
        let text = "El usuario o la contraseña son incorrectos. Revisa el portal.";
        assert_eq!(redact_sensitive(text), text);
    }

    #[test]
    fn redactor_elimina_credenciales_exactas() {
        let redactor = Redactor::for_credentials("alice", "hunter2");
        let text = "alice falló con hunter2; malice y hunter2x no son secretos.";
        let output = redactor.sanitize(text);
        assert!(!output.contains("alice falló"));
        assert!(!output.contains("hunter2"));
        assert!(
            output.contains("malice"),
            "no debe romper palabras parecidas"
        );
        assert!(output.contains("[REDACTADO] falló con [REDACTADO]"));
    }

    #[test]
    fn redaccion_es_idempotente() {
        let redactor = Redactor::for_credentials("alumno", "s3cr3t");
        let text = "usuario=alumno pass=s3cr3t Basic dXNlcjpwYXNz";
        let once = redactor.sanitize(text);
        let twice = redactor.sanitize(&once);
        assert_eq!(once, twice);
    }

    #[test]
    fn no_confunde_claves_parecidas() {
        let text = "user-agent=curl userland=ok auth_pass=secreto";
        let output = redact_sensitive(text);
        assert!(output.contains("user-agent=curl"));
        assert!(output.contains("userland=ok"));
        assert!(!output.contains("secreto"));
    }
}
