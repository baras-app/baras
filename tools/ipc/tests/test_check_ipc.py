import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from check_ipc import calls, command_problems, commands, event_problems, registered, script_calls

BACKEND = """
type Icons<'a> = State<'a, Option<Arc<IconCache>>>;
#[tauri::command]
pub async fn open_log(
    icons: Icons<'_>,
    handle: State<'_, ServiceHandle>,
    // the file
    log_path: PathBuf,
    fight_id: Option<u64>,
) -> Result<(), String> {}
#[tauri::command]
pub fn list(app: AppHandle) -> Vec<(String, u32)> {}
"""
PAGE = """
async fn invoke(cmd: &str, args: JsValue) -> JsValue {
    try_invoke(cmd, args).await.unwrap_or(JsValue::NULL)
}
pub async fn open(path: &str) {
    let obj = js_sys::Object::new();
    js_set(&obj, "logPath", &path.into());
    invoke("open_log", obj.into()).await;
}
pub async fn list() { invoke("list", JsValue::NULL).await; }
"""


class Commands(unittest.TestCase):
    def problems(self, page=PAGE, names=frozenset({"open_log", "list"})):
        return list(command_problems(commands([BACKEND]), set(names), calls(page)))

    def test_matching(self):
        self.assertEqual(commands([BACKEND]), {"open_log": {"logPath": False, "fightId": True}, "list": {}})
        self.assertEqual(self.problems(), [])

    def test_wrong_argument(self):
        found = self.problems(PAGE.replace('"logPath"', '"log_path"'))
        self.assertEqual(found, ["open: open_log takes no argument log_path", "open: open_log is missing logPath"])

    def test_unknown_and_uncalled(self):
        found = self.problems(PAGE.replace('invoke("list"', 'invoke("lists"'))
        self.assertEqual(found, ["list: no command lists", "command list is never called"])

    def test_not_written_out(self):
        found = self.problems(PAGE.replace('invoke("list"', "invoke(name"))
        self.assertIn("list: the command is not written out, so it can't be checked", found)

    def test_unregistered(self):
        self.assertEqual(registered("tauri::generate_handler![\n  commands::open_log,\n  // x\n  #[cfg(desktop)]\n  a::b::list,\n]"), {"open_log", "list"})
        self.assertEqual(self.problems(names={"list"}), ["command open_log is not in generate_handler"])

    def test_script(self):
        self.assertEqual(script_calls("x.invoke('log', { level, text: t }).catch()"), [("script", "log", {"level", "text"})])


class Events(unittest.TestCase):
    EVENTS = 'pub const CONFIG_CHANGED: &str = "config-changed";'

    def problems(self, backend, page):
        return list(event_problems(self.EVENTS, backend, page))

    def test_matching(self):
        self.assertEqual(self.problems("app.emit(events::CONFIG_CHANGED, ())", "on(&tx, events::CONFIG_CHANGED, f)"), [])

    def test_nobody_listens(self):
        found = self.problems("app.emit(events::CONFIG_CHANGED, ())", "")
        self.assertEqual(found, ["event CONFIG_CHANGED is not listened to by the page"])

    def test_written_out(self):
        found = self.problems("app.emit(events::CONFIG_CHANGED, ())", 'on(&tx, "config-changed", f); events::CONFIG_CHANGED')
        self.assertEqual(found, ['"config-changed" is written out. Use events::CONFIG_CHANGED'])

    def test_no_constant(self):
        found = self.problems('app.emit("other", ()); events::CONFIG_CHANGED', "events::CONFIG_CHANGED")
        self.assertEqual(found, ['event "other" has no constant in events.rs'])


if __name__ == "__main__":
    unittest.main()
