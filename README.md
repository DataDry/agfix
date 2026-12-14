# agfix

Патчер региона-гейта Antigravity CLI (`agy`) для Windows + диагностика.

`agy` после логина показывает «Your current account is not eligible for Antigravity,
because it is not currently available in your location». Это клиентский флаг
`ineligible` из ответа eligibility-проверки. `agfix` переименовывает это поле в
бинарнике той же длины (`ineligible` → `inexigible`, `ineligible_tiers` →
`inexigible_tiers`), чтобы клиент его не находил. Сетевой слой (v2rayN TUN)
при этом не трогается — он уже обеспечивает правильный выход.

## Сборка

```powershell
cargo build --release
# результат: target\release\agfix.exe
```

## Команды

| Команда | Что делает |
|---|---|
| `agfix detect` | найти `agy.exe`, версия Go, состояние патча |
| `agfix patch` | забэкапить и запатчить бинарник (атомарно, идемпотентно) |
| `agfix unpatch` | восстановить оригинал из бэкапа (байт-точная проверка) |
| `agfix status` | полный отчёт: состояние, digest'ы, журнал |
| `agfix diagnose [--geo] [--text FILE]` | TLS-зонды эндпоинтов, exit IP, классификация вывода agy |
| `agfix endpoint` / `agfix endpoint --set` | убрать/выставить `CLOUD_CODE_URL` (user env) |
| `agfix rules` | фрагменты правил маршрутизации (xray / sing-box / v2rayN) |

Опции: `--file PATH` (цель, по умолчанию найденный `agy.exe`),
`--force-kill` (остановить процессы agy перед патчем).

## Откат

Бэкапы и журнал лежат ВНЕ каталога приложения:
`%LOCALAPPDATA%\agfix\backups\<sha256-оригинала>\agy.exe.orig` + `meta.json`,
`%LOCALAPPDATA%\agfix\journal.jsonl`.

`agfix unpatch` восстановит оригинал и проверит его sha256. Если файл менялся
внешне (обновление agy) — unpatch откажется перезаписывать; просто переустановите
agy или запатчите снова (`agfix patch`).

## Что НЕ чинит agfix (важно)

- **`#3501` / «valid license» / «Verification Required»** — ошибки на стороне
  аккаунта Google. Ни патч, ни сеть их не лечат.
- **Квоты/rate-limit** — ждать или другой аккаунт/проект.
- **Серверный гейт `FAILED_PRECONDITION (400): User location is not supported`**
  — проверяется на сервере внутри TLS, патчу неподвластен. Лечится только
  сменой выхода: в v2rayN переключите сервер с меткой «(AI)» (FR/CZ/PL/CH/SE/NL/FI/UK).
- Если exit IP помечен Google — `agfix diagnose --geo` покажет страну выхода.

## Безопасность

- Никакого стороннего кода не исполняется и не скачивается; весь код — наш.
- Патч — детерминированное побайтовое переименование, без внедрения кода.
- Перед записью бэкап; запись атомарная (temp + rename); при блокировке файла
  (запущенный agy) — отказ с подсказкой, а не половинчатая запись.
- Неопознанное состояние (частично запатченный бинарник, чужой файл) — отказ.

## Типичный поток

```powershell
agfix detect          # убедиться, что бинарник найден и он Stock
agfix patch           # патч (закройте agy beforehand)
agy                   # логин — гейт должен исчезнуть
agfix status          # Patched
# если модель ругается 400 location — см. «Что НЕ чинит» выше
```
