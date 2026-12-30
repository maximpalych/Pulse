# Pulse changelog · История изменений

[English guide](docs/en/release.md) · [На русском](docs/ru/release.md)

## Unreleased

- Added four-part IPv4 entry and a local SSH key picker. The MikroTik wizard checks permissions before issuance and retries network failures during startup. The API key is optional for the HTTPS check.
- Добавлены ввод IPv4 по октетам и выбор файла SSH-ключа. Мастер MikroTik проверяет права до выпуска и повторяет запросы при сетевых ошибках во время запуска. Для проверки HTTPS ключ API необязателен.

- Optional one-time MikroTik HTTPS provisioning over SSH/SFTP, with a configuration backup and API verification. Added manual container mount instructions.
- Добавлены разовая настройка HTTPS на MikroTik через SSH/SFTP, резервная копия YAML, проверка API и инструкция по монтированию сертификатов.

- Generate and renew HTTPS certificates locally or import a private root CA for a specific Mihomo URL. Windows trust remains the default.
- Добавлены выпуск и перевыпуск HTTPS-сертификатов на ПК и импорт собственного корневого CA для конкретного адреса Mihomo. По умолчанию сертификаты проверяет Windows.

- Add optional read-only RouterOS 7 telemetry over SSH with an independent Mihomo API connection.
- Добавлена необязательная телеметрия RouterOS 7 по SSH с отдельным подключением к API Mihomo.

## 1.0.8

- Move the entire Windows profile from PulsePreview03 to Pulse on first launch. Rename owned startup entries where Windows has no saved startup decision.
- При первом запуске профиль целиком переносится из PulsePreview03 в Pulse. Имя записи автозапуска меняется, если Windows не сохранила для неё отдельное решение.

- Updates started in Pulse now reopen the installed or portable copy in the tray. The Windows sign-in setting stays unchanged.
- После обновления из Pulse обычная и переносная версии снова запускаются в трее. Настройка запуска при входе в Windows сохраняется.

## 1.0.7

- Coordinate concurrent SSH and CGI checks, keep TCP per device and discard old route measurements. Improve counter validation, profile persistence, update cleanup and downgrade checks.
- Общие проверки OpenWrt для нескольких ПК, индивидуальные замеры TCP и сброс старых результатов при смене маршрута. Исправлены проверки счётчиков, сохранение профиля, очистка загрузок и защита от понижения версии.

## 1.0.6

- Check stable GitHub releases from the tray or automatically. Confirm downloads and installation separately. Local installation from a manifest remains available.
- Добавлена автоматическая и ручная проверка стабильных релизов GitHub. Загрузка и установка требуют отдельного подтверждения. Сохранена установка из локального файла.

## 1.0.5

- Separate event matching, filtering and pagination from the Windows view. Read the local log off the UI thread.
- Share a session and cancellation signal across workers. Stop scheduling work during shutdown.
- Break up dashboard and server rendering and share drawing primitives.
- Separate endpoint validation, SSH transport and OpenClash commands.
- Detect OpenWrt interface hints and storage layouts. Restrict temporary TCP probes to a verified LAN and the expected firewall chains.

## 1.0.4

- Bound profile reads and service history. Cache local journal pages briefly.
- Handle failed commands and GDI resources, keep TCP samples aligned with server membership.
- Align HTTP success criteria, preserve CGI timestamps and validate local domain suffixes.
- Stream installer verification, unify socket dependencies and enforce installer testing.

## 1.0.3

- Reconnect after SSH transport failures and preserve interface choices.
- Validate SSH and CGI profile boundaries and avoid duplicate WAN alerts.
- Keep installed and portable updates separate and protect unrelated startup entries.
- Tighten the source archive allowlist and refresh third-party notices.

## 1.0.2

- Replaced the Windows loopback bridge with built-in SSH telemetry, site checks, events, group probes, optional direct TCP tests and CMS replication.
- Windows startup now runs Pulse directly.

## 1.0.1

- Added direct SSH discovery for OpenClash, basic router metrics and controller selection.
- Prefer a server pool referenced by a compatible selector.

## 1.0.0 · Кандидат на выпуск

- Для установщика добавлен изолированный тест установки, замены файлов предыдущей версии, удаления и повторной установки.
- В свойствах Pulse.exe видны версия продукта и автор. Сборка формирует контрольные суммы и поддерживает опциональную подпись Windows.
- Для всех меток глобуса указаны источники или описание условного положения. Координаты можно воспроизвести по инструкции в [THIRD_PARTY.md](THIRD_PARTY.md).

## 0.9.0 · Предварительная версия

- Добавлены лицензия MIT, уведомления о сторонних компонентах и инструкции по сборке и безопасной передаче отчётов об ошибках.
- Перед обновлением Windows-клиент сверяет версию внутри установщика с версией из файла Pulse-update.json. Установщик по-прежнему нужно получать из доверенного источника.
- Перед ручным переключением Pulse повторно проверяет группы Mihomo. Если после обновления подписки сервер исчез из группы, переключение отменяется.
- Деинсталлятор очищает запись автозапуска, только если она относится к удаляемой установке. Профиль и журнал сохраняются.
- Исправлена кодировка русских сообщений о событиях и стабильности серверов в адаптере OpenWrt.
- Импорт адресов TCP для OpenWrt корректнее обрабатывает имена групп в UTF-8 и отдельные ошибки DNS.

## 0.6.0

- Установщик для текущего пользователя и ручное обновление из локального пакета.
- Проверка совместимости групп и диагностика списка TCP.

## 0.5.0

- Английский интерфейс, светлая тема, шесть масштабов от 80 до 150%.
- Импорт адресов из профиля Mihomo в расширенном адаптере OpenWrt.

## 0.4.0

- Настраиваемые сервисы, уведомления, пороги и интервалы проверок.

## 0.3.0

- Расширенный адаптер OpenWrt и дополнительные показатели роутера.
