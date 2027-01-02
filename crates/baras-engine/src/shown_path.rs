use std::fmt;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::sync::LazyLock;

static HOME: LazyLock<Option<PathBuf>> = LazyLock::new(|| dirs::home_dir().filter(|home| home.parent().is_some()));

const HOME_NAME: &str = if cfg!(windows) { "%USERPROFILE%" } else { "~" };

/// A path as log lines and error texts write it: without the home folder, which has the user's name in it
pub fn shown(path: &Path) -> ShownPath<'_> {
    ShownPath {
        path,
        home: HOME.as_deref(),
    }
}

pub struct ShownPath<'a> {
    path: &'a Path,
    home: Option<&'a Path>,
}

impl fmt::Display for ShownPath<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.home.and_then(|home| self.path.strip_prefix(home).ok()) {
            Some(rest) if rest.as_os_str().is_empty() => f.write_str(HOME_NAME),
            Some(rest) => write!(f, "{HOME_NAME}{MAIN_SEPARATOR}{}", rest.display()),
            None => self.path.display().fmt(f),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_home_folder_is_left_out() {
        let home = Path::new("home").join("someone");
        let show = |path: &Path| {
            ShownPath {
                path,
                home: Some(&home),
            }
            .to_string()
        };
        assert_eq!(
            show(&home.join("logs").join("a.txt")),
            format!("{HOME_NAME}{MAIN_SEPARATOR}logs{MAIN_SEPARATOR}a.txt")
        );
        assert_eq!(show(&home), HOME_NAME);
        assert_eq!(show(Path::new("games/logs")), "games/logs");
        assert_eq!(show(Path::new("home/someone_else/a.txt")), "home/someone_else/a.txt");
    }
}
