# Oxide Browser

Ядро настольного браузера на Rust 2024. Сейчас это библиотека навигации. Сетевой загрузчик, HTML, отрисовка и окно запланированы в [PLAN.md](PLAN.md). Правила разработки собраны в [AGENTS.md](AGENTS.md).

## Сборка и проверка

Нужны стабильный Rust и системный линкер. В PowerShell, если Cargo отсутствует в PATH, выполните в текущем сеансе:

~~~powershell
$env:Path = "$HOME\.cargo\bin;$env:Path"
~~~

~~~sh
cargo build
cargo test --all-targets
cargo fmt --check
cargo clippy --all-targets -- -D warnings
~~~

## Навигация

Каждая вкладка хранит ограниченное число адресов в памяти. Библиотека url разбирает HTTP(S)-адреса и разрешает ссылки относительно последней подтверждённой страницы. Пример имитирует успешную загрузку без сети.

~~~rust
use oxide_browser::{Action, Tab};

let mut tab = Tab::new(100.try_into().unwrap());
let request = tab.begin(Action::Open("https://example.org/")).unwrap().unwrap();
tab.commit(&request, request.url().clone()).unwrap();
assert_eq!(tab.current().unwrap().host_str(), Some("example.org"));
~~~

При перенаправлении передайте в commit итоговый URL. При ошибке вызовите cancel. Новый допустимый запрос отменяет предыдущий, даже если адрес совпадает. Для Back, Forward и Reload результат Ok(None) означает, что действие недоступно. Примеры граничных случаев есть в [тестах](tests/navigation.rs).
