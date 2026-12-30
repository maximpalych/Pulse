# Дополнительная телеметрия OpenWrt

[English guide](https://github.com/maximpalych/Pulse/blob/v1.0.8/docs/en/telemetry.md) · [На русском](https://github.com/maximpalych/Pulse/blob/v1.0.8/docs/ru/telemetry.md)

Модуль openwrt/telemetry.lua возвращает таблицу полей для добавления в ответ адаптера. Он читает уже подготовленные локальные данные. Запросов к провайдерам и контроллеру нет. Вызов Lua 5.1 принимает настройки и текущее время Unix в секундах.

```lua
local extra = telemetry.collect({
  failopen_file = "/var/run/pulse/status.json",
  backup_file = "/var/run/pulse/status.json",
  pc_backup_file = "/var/run/pulse/status.json",
  subscription_file = "/var/run/pulse/status.json",
  events_file = "/var/run/pulse/status.json",
  stability_file = "/var/run/pulse/status.json"
}, os.time())
```

Пример формата status.json

```json
{
  "failopen": "normal",
  "backup": 1700000000,
  "pc_backup": 1700000100,
  "subscription": {
    "status": "ok",
    "checked": 1700000000,
    "updated": 1699999900,
    "expire": 1900000000,
    "upload": 100000,
    "download": 400000,
    "total": 10000000
  },
  "events": [
    {"time": 1700000001, "scope": "route", "phase": "up"},
    {"time": 1700000000, "scope": "route", "phase": "down"}
  ],
  "stability": {"nodes": {"Berlin": {"history": "011", "reason": "eligible"}}}
}
```

У каждого поля может быть свой файл. Источники задаёт локальный администратор. Используйте абсолютные пути к обычным файлам в каталоге, защищённом от записи посторонними. Внешний сборщик отвечает за актуальность и заменяет файлы атомарно. Удаляйте недостоверные данные при остановке сборщика. Модуль не выполняет резервное копирование, обновление подписки или переключение маршрута.

- failopen_file принимает также одну строку normal, waiting, direct, recovering или error. Неизвестный режим пропускается.
- backup_file и pc_backup_file могут содержать по одному Unix timestamp последней успешной копии. Время изменения файла не используется.
- subscription_file принимает объект подписки либо одну строку subscription-userinfo с числовыми параметрами upload, download, total в байтах и expire в секундах Unix. Для отображения статуса проверки передайте JSON с полем status равным ok или error. Наличие лимита само по себе не подтверждает успешность обновления.
- events_file принимает также массив событий. Допустимые scope — route, mihomo, wan, subscription, backup, router и failopen. Допустимые phase — up, down, switch и ok. Показываются 100 новейших записей из первых 512. Отображаемый текст формируется из известных кодов. Исходные сообщения журнала остаются на роутере.
- stability_file принимает также объект с полем nodes. Последние 20 наблюдений в history записываются символами 1 и 0 от старых к новым. Процент и число успешных проверок подряд рассчитываются по истории. Необязательные reason — eligible или cooldown. Поле until задаёт время окончания паузы.
- Если история отсутствует, proxies_file может указать локальный JSON-снимок ответа Mihomo /proxies. Положительное значение delay означает успех, нулевое — сбой. Состав и частоту наблюдений определяет контроллер. Группы с полем all исключаются.

Обычный JSON ограничен 256 КиБ, отдельный снимок proxies_file — 1 МиБ, одиночная строка — 4 КиБ. В ответ попадает до 256 имён узлов длиной до 160 байт. Названия отображаются клиенту, поэтому не помещайте в них приватные сведения. Пропущенные или некорректные данные остаются неизвестными. Не указывайте пути к полным журналам, ключам или файлам подписок со ссылками.
