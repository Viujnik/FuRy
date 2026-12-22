# Hotlap Grid

Локальный сайт для заездов на время в оригинальной Assetto Corsa. Слева рейтинг выбранной трассы и поиск. Справа последние попытки. Можно войти через Steam, создать заезд, загрузить круг и скачать исходный ghost другого пилота. При первом запуске база пуста. [Как устроен пример](../../ARCHITECTURE.md#hotlap-grid)

## Запуск на Mac

Из корня FuRy. Нужны Rust, C++20, CMake 3.24+, OpenSSL 3, zlib, Node с npm и утилиты PostgreSQL. На Mac с PostgreSQL 15 из Homebrew добавь его утилиты в PATH.

```sh
export PATH="$(brew --prefix postgresql@15)/bin:$PATH"
bash examples/hotlap-grid/run.sh
```

Открой [Hotlap Grid](http://127.0.0.1:8011/). Первый запуск собирает C++ и фронтенд. Приложение хранит PostgreSQL и ghost-файлы в `target/hotlap-state`. Остановить можно через Ctrl+C. `HOTLAP_PORT=8012` меняет порт. `HOTLAP_STATE_DIR` задаёт отдельный каталог данных.

В настройках заезда укажи ID папки трассы, конфигурацию, ID машины и версию контента. Одна таблица работает для базовой игры, DLC и модов. Сборки с одинаковыми папками различаются версией или отпечатком. Помощник может посчитать совместный SHA-256 по двум выбранным файлам. Участники должны выбрать те же файлы трассы и машины в том же порядке.

```sh
target/hotlap-grid/hotlap-watcher --fingerprint /path/to/track-asset /path/to/car-asset
```

## Помощник

По умолчанию оригинальная игра сохраняет ghost в `Documents/Assetto Corsa/GhostCar`. Для Proton открой папку Documents в префиксе игры `244210`, а для Wine или CrossOver выбери фактическую папку внутри префикса. [Где Proton хранит сохранения](https://github.com/ValveSoftware/Proton/wiki/Proton-FAQ#where-are-my-saved-games-located)

```sh
target/hotlap-grid/hotlap-watcher "/path/to/Assetto Corsa/GhostCar" \
  --site http://127.0.0.1:8011
```

В [окне помощника](http://127.0.0.1:8013/) автоматически появится новое имя файла, когда размер и время изменения совпадут в двух проверках. В профиле на сайте возьми код помощника, а со страницы рейтинга скопируй ID заезда. Укажи время круга и нажми **Отправить ghost**. Код живёт 24 часа, разрешает только отправку и отзывается из профиля. Помощник держит его в текущей форме браузера.

Без `--site` программа печатает обнаруженные изменения в терминал. В режиме ожидания она делает один системный запрос метаданных на ghost-файл за проход. При отправке делает временную копию одного файла. Сохранённые в игре ghost остаются в исходном виде. Время берётся из формы и остаётся заявленным пилотом.

Для отдельной сборки помощника на системах с C++20, OpenSSL 3 и zlib:

```sh
cmake -S examples/hotlap-grid -B target/hotlap-watch -DHOTLAP_BUILD_SERVER=OFF
cmake --build target/hotlap-watch --config Release
```

На Windows можно предоставить OpenSSL и zlib через CMake toolchain vcpkg и использовать Visual Studio 2022. В этой итерации наблюдение и загрузка проверены на macOS. Запуск на Linux, Windows и импорт настоящего файла в игру требуют проверки на соответствующих установках.

## Проверки и замеры

```sh
bash examples/hotlap-grid/run.sh test
HOTLAP_REUSE_BUILD=1 bash examples/hotlap-grid/run.sh bench
FURY_PYTHON=python3.14 bash scripts/check-bindings.sh
GOEXPERIMENT=cgocheck2 bash examples/hotlap-grid/interop/run.sh
```

`test` создаёт временную базу. Тест проверяет настоящий Steam URL, состояние и отмену входа. Для сценария публикации он создаёт сессию в тестовой БД. Настоящий ответ Steam после входа нужно проверить с игровым аккаунтом. Свою учётную запись пользователь вводит только на стороне Steam. [Valve Steamworks](https://partner.steamgames.com/doc/features/auth?l=english)

Сценарий загрузки проверяет файл от изменения на диске до скачивания с сайта, повтор запроса, область действия кода помощника, прямую ссылку в большой каталог и параллельную запись на границе квоты. Бенчмарк поднимает отдельную БД с 10 000 попыток, измеряет локальный HTTP и память. [Методика и результаты](../../benches/README.md)

## Хранилище

C++ сервер подключается к PostgreSQL через `fury::Postgres`. Рейтинг доступен как JSON для сайта, а заголовок `Accept: application/vnd.fury` на `/api/board?circuit=…` отдаёт те же строки напрямую в кадрах v3. Файлы хранятся на диске по SHA-256. Бинарная передача сохраняет исходные байты.

После остановки сервера `bash examples/hotlap-grid/run.sh audit-files` считает файлы без ссылки из PostgreSQL. Явная команда `prune-old-files` удаляет только файлы старше суток, у которых нет записи в базе, и остатки временных загрузок такого же возраста. Сервер и обслуживание используют одну блокировку каталога.

Для развёртывания за HTTPS-прокси бинарник принимает `HOTLAP_ORIGIN` с публичным URL, `HOTLAP_PORT` для loopback, `HOTLAP_DATABASE_URL`, `HOTLAP_WEB_ROOT` и `HOTLAP_GHOST_DIR`. Прокси сохраняет публичный `Host` из указанного origin. Схема находится в [schema.sql](server/db/schema.sql). Публичный запуск и нагрузки вне локального Mac в этой версии пока не проверены.
