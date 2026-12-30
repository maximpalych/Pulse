# Security policy · Безопасность

## Reporting a vulnerability

Use GitHub's private vulnerability reporting option if available. Otherwise ask the maintainer to establish a private channel without disclosing details in public. Never post credentials, exploit details, raw logs or real configurations in issues. Include the Pulse version, Windows version, connection mode, impact and minimal steps using synthetic data. Revoke exposed credentials immediately.

Review [access and storage](docs/en/security.md) · [Защита данных](docs/ru/security.md)

## Local HTTPS / Локальный HTTPS

The [certificate wizard](docs/en/https.md) writes an unencrypted `mihomo.key` in a new private folder. Use a secure channel to deploy it and delete the PC copy. Keep the optional DPAPI-protected CA key on the issuing PC. A compromised Windows account can use it. Never share exports in bug reports. Private CA mode verifies the certificate chain, dates and host without online revocation checks.

[Мастер сертификатов](docs/ru/https.md) создаёт незашифрованный `mihomo.key` в отдельной закрытой папке. Переносите ключ по защищённому каналу и удалите копию на ПК. Сохранённый по выбору пользователя ключ CA защищён DPAPI, но доступен программам с правами этого пользователя. Не прикладывайте экспорт к отчётам. В режиме частного CA проверяются цепочка, сроки и имя узла, без сетевой проверки отзыва.

## MikroTik RouterOS 7

Use a dedicated `ssh,read` account for [telemetry](docs/en/routeros.md). [HTTPS provisioning](docs/en/https.md) uses a separate privileged SSH session and can interrupt service. Verify the host fingerprint independently. Restrict access to the unencrypted server key, YAML backups and router logs. Check for leftover exports after an interruption. Revoke temporary provisioning permissions after setup. Enabling HTTPS leaves any existing HTTP listener in place; restrict access separately.

Для [мониторинга](docs/ru/routeros.md) выделите пользователя с правами `ssh,read`. [Настройка HTTPS](docs/ru/https.md) использует отдельный административный вход и прерывает соединения контейнера. Сверьте отпечаток SSH по независимому каналу. Ограничьте доступ к незашифрованному ключу сервера, копиям YAML и журналам роутера. При обрыве связи проверьте остатки экспорта. После настройки отзовите временные права. Включение HTTPS сохраняет прежний HTTP; отдельно ограничьте доступ к нему.

## OpenWrt SSH mode

A private router IP selects a privileged SSH session. Only use this with a trusted router and Windows account. The profile stores the SSH password using current-user DPAPI. The first connection requires confirmation of the host key before authentication. Later mismatches fail closed. For an intentional key rotation, verify the new fingerprint out of band and remove the corresponding ssh-IP.pin under the profile directory before connecting again. An SSH root login has administrator rights even when the interface is in read-only mode. The controller credential is read on the router. TCP probes are off by default. When explicitly enabled, each measurement temporarily permits direct traffic from the SSH client IPv4 and MAC on the LAN bridge to the selected servers and ports, using the configured probe TTL. The set elements expire after 25 seconds. This is limited by address and TTL, not process identity. Encrypted archive sync is a separate opt-in and acknowledges the latest verified copy on the router. Acknowledgments are shared across PCs.

## Профиль и журнал

Клиент Windows сохраняет один профиль в `%LOCALAPPDATA%\Pulse\profile.dpapi`. Начиная с 1.0.8 клиент переносит каталог PulsePreview03 целиком при первом запуске. Защита Windows DPAPI привязана к текущему пользователю. Программы, работающие с его правами, потенциально могут прочитать данные.

Журнал хранится отдельно, в открытом виде. В нём могут быть названия серверов, сервисов и время событий. Не передавайте папку профиля, даже если вы пользуетесь переносной версией. Для очистки сначала отключите автозапуск, закройте Pulse через трей и убедитесь, что профиль и история больше не нужны. Удаление программы само по себе их не стирает.

## Доступ к сети

- Держите контроллер Mihomo и CGI в доверенной сети. Для удалённого подключения используйте HTTPS с доверенным сертификатом или туннель с локальным входом. Не открывайте административные интерфейсы в интернет.
- Задайте разные ключи для контроллера и адаптера. «Только просмотр» ограничивает действия клиента. Права самого ключа определяет сервер. Смена узла может затронуть всю группу.
- Включайте TCP только для доверенного адаптера и проверенного списка адресов. Компьютер устанавливает реальные соединения с портами серверов. Прямые проверки могут раскрыть адрес выхода вашей сети. Отключите TCP, если политика сети запрещает этот маршрут.
- Список разрешённых доменов для сравнения маршрутов задаёт администратор адаптера. При использовании DNS через SOCKS5 ограничения адресов назначения должен обеспечивать прокси. Подробнее в [CHECKS.md](CHECKS.md) и [OPENWRT.md](OPENWRT.md).

## Обновления

Используйте доверенный источник для обоих файлов пакета. Сравнение SHA-256 с локальным JSON защищает от случайного повреждения. Если кто-то заменит и установщик, и JSON, контрольная сумма не установит подлинность издателя. При сомнениях отмените запуск.

## Сообщение о проблеме

У проекта пока нет выделенного закрытого канала для сообщений об уязвимостях. До согласования приватной передачи с владельцем не публикуйте детали эксплуатации, необработанные журналы или конфигурации.

Подготовьте версию Pulse, версию Windows, тип подключения, ожидаемое и фактическое поведение. Для воспроизведения подойдут синтетические данные стенда. Удалите ключи, URL подписок, реальные имена, IP-адреса и идентификаторы устройств. Если секрет уже раскрыт, отзовите его на соответствующем сервисе и замените в профиле.
