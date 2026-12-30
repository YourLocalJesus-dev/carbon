//! How the browser introduces itself to websites.

use servo::UserAgentPlatform;

/// Servo's user agent with this browser's own name in it, so that sites can recognize it. It keeps
/// "Firefox", which Servo has there because many sites look for a name that they know. Some servers
/// refuse "Firefox" without "Gecko" as malformed (PlayFab, which signs players in to games), so that
/// is there too, with the date that never changes.
pub fn user_agent() -> String {
    let name = concat!("CarbonNative/", env!("CARGO_PKG_VERSION"), " Firefox/");
    UserAgentPlatform::default()
        .to_user_agent_string()
        .replace("Servo/", "Gecko/20100101 Servo/")
        .replace("Firefox/", name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_our_name_between_the_others() {
        let user_agent = user_agent();
        let names: Vec<_> = user_agent
            .split(' ')
            .filter_map(|part| part.split_once('/'))
            .map(|(name, _)| name)
            .collect();
        assert_eq!(
            names,
            ["Mozilla", "Gecko", "Servo", "CarbonNative", "Firefox"]
        );
    }
}
