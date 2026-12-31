# Аутентификация
sign-in = Войти через TIDAL
sign-in-prompt = Войдите, чтобы получить доступ к вашей музыке
sign-in-title = Вход в TIDAL
sign-out = Выйти
sign-in-button = Войти
open-browser = Открыть браузер
cancel = Отмена
verifying-auth = Проверка аутентификации...
verifying-auth-wait = Пожалуйста, подождите, пока мы подтвердим ваш вход.
login-step-browser = 1. Откройте страницу входа TIDAL и войдите:
login-returns-here = После входа вы сразу вернётесь сюда — копировать ничего не нужно.
login-step-paste = 2. Затем браузер попадёт на страницу, которая не загрузится. Скопируйте её адрес и вставьте сюда:
login-redirect-placeholder = https://tidal.com/android/login/auth?code=…
login-finish = Завершить вход
login-retry = Эта ссылка для входа уже использована или истекла — откройте браузер снова и скопируйте новый адрес.
preparing-login = Подготовка входа...

# Навигация
back = Назад
search = Поиск
settings = Настройки

# Состояния загрузки
loading = Загрузка...
loading-albums = Загрузка альбомов...
loading-artist = Загрузка исполнителя...
loading-mixes = Загрузка миксов...
loading-playlists = Загрузка плейлистов...
loading-tracks = Загрузка треков...
loading-radio-tracks = Загрузка треков радио...
loading-recommendations = Загрузка…
loading-followed-artists = Загрузка отслеживаемых исполнителей...
searching = Поиск...

# Пустые состояния
no-albums-found = Альбомы не найдены
no-mixes-found = Миксы не найдены
no-playlists-found = Плейлисты не найдены
no-tracks-album = В этом альбоме нет треков
no-tracks-mix = В этом миксе нет треков
no-tracks-playlist = В этом плейлисте нет треков
no-radio-tracks = Треки радио не найдены
no-results = Результатов не найдено
no-favorite-tracks = Избранных треков не найдено
no-followed-artists = Нет отслеживаемых исполнителей
no-history = Истории прослушивания пока нет
enter-search-term = Введите поисковый запрос
not-signed-in = Вход не выполнен

# Главный экран
collection = Коллекция
history = История
feed = Лента
explore = Обзор
mixes-and-radio = Миксы и Радио
no-feed = Нет активности в ленте
no-explore = Сейчас нечего смотреть
feed-new-updates = Новые обновления
feed-last-week = На прошлой неделе
feed-last-month = В прошлом месяце
feed-older = Ранее

# Заголовки разделов
albums = Альбомы
artists = Исполнители
playlists = Плейлисты
videos = Видео
tracks = Треки
favorite-tracks = Избранные треки

# Подробности об исполнителе
top-tracks = Лучшие треки
discography = Дискография
popularity = Популярность: {$value}
artist-top-tracks-context = {$artist} — Лучшие треки

# Подробности о треке
more-albums-by = Другие альбомы {$artist}
related-albums = Похожие альбомы
related-artists = Похожие исполнители

# Радио трека
track-radio = Радио «{$title}»
track-radio-fallback = Радио трека

# Метки по умолчанию
fallback-track = Трек
fallback-artist = Исполнитель
fallback-album = Альбом
fallback-mix = Микс
fallback-playlist = Плейлист

# Метаданные
released = Дата выхода: {$year}
quality-label = Качество: {$quality}
track-count = {$count} {$count ->
    [one] трек
    [few] трека
    [many] треков
   *[other] треков
}
video-count = {$count} видео
artist-count = {$count} {$count ->
    [one] исполнитель
    [few] исполнителя
    [many] исполнителей
   *[other] исполнителей
}

# Поиск
search-placeholder = Поиск треков, альбомов, исполнителей...
search-top = Лучшее
load-more = Загрузить ещё

# Отладка
debug-unoptimized = (без оптимизации)

# Настройки
audio-quality = Качество звука
quality-description-low = Минимальный расход трафика
quality-description-high = С потерями, но экономит трафик
quality-description-lossless = CD-качество
quality-description-hires = Нужна подписка с поддержкой Hi-Res
account = Аккаунт
about = О программе
version = Версия
explicit = Ненормативная лексика
logging = Журналирование
logging-description = Сколько Maré записывает в системный журнал. Применяется сразу.

# История
clear-history = Очистить историю
history-filter-placeholder = Фильтр истории…
favorite-tracks-filter-placeholder = Фильтр избранных треков…
sort-name = А–Я
sort-date-added = Дата добавления
sort-last-updated = Последнее обновление

# Changing playlists
add-to-playlist = Добавить в плейлист
new-playlist = Новый плейлист
playlist-name = Название плейлиста
playlist-private = Личный
playlist-public = Публичный
create-playlist = Создать
added-to-playlist = Добавлено в { $playlist }
already-in-playlist = Уже в { $playlist }
delete-playlist = Удалить плейлист
delete-playlist-confirm = Удалить «{ $playlist }»? Это действие нельзя отменить.
delete = Удалить
deleted-playlist = Плейлист { $playlist } удалён

# Updates
update-available = Доступен Maré Player { $version }
update-whats-new = Что нового
check-for-updates = Проверять обновления
check-for-updates-description = Раз за запуск спрашивает GitHub, вышла ли новая версия.

# Подсказки
tooltip-search = Поиск
tooltip-settings = Настройки
tooltip-shuffle-play = Случайное воспроизведение
tooltip-reverse-order = Обратный порядок
tooltip-refresh = Обновить
tooltip-previous-track = Предыдущий трек
tooltip-next-track = Следующий трек
tooltip-pause = Пауза
tooltip-play = Воспроизвести
tooltip-stop = Остановить
tooltip-go-to-track-radio = Перейти к радио трека
tooltip-share = Поделиться
tooltip-video-popout = Открыть видео в отдельном окне
tooltip-video-inline = Показать видео внутри панели
tooltip-add-to-favorites = Добавить в избранное
tooltip-remove-from-favorites = Удалить из избранного
tooltip-follow-artist = Подписаться на исполнителя
tooltip-unfollow-artist = Отписаться от исполнителя
tooltip-enable-shuffle = Включить перемешивание
tooltip-disable-shuffle = Отключить перемешивание
tooltip-mode-normal = Режим воспроизведения: Обычный (нажмите для переключения)
tooltip-mode-shuffle = Режим воспроизведения: Перемешивание (нажмите для переключения)
tooltip-mode-repeat-all = Режим воспроизведения: Повтор всех (нажмите для переключения)
tooltip-mode-repeat-track = Режим воспроизведения: Повтор трека (нажмите для переключения)
tooltip-volume = Громкость: {$percent}%

# Кнопки
refresh = Обновить

# Поделиться
share = Поделиться
share-description = Создать ссылку song.link и скопировать в буфер обмена
share-track = Поделиться треком: {$title}
share-album = Поделиться альбомом: {$title}

# Контекстные метки (для контекста очереди воспроизведения)
context-favorites = Избранное
context-history = История
context-search = Поиск

# Lyrics
lyrics-title = Текст — {$title}
lyrics-title-fallback = Текст песни
loading-lyrics = Загрузка текста…
no-lyrics-available = Текст для «{$title}» недоступен.
lyrics-provider = Текст от {$provider}

# Авторы
credits-title = Авторы — {$title}
credits-title-fallback = Авторы
loading-credits = Загрузка сведений об авторах…
no-credits-available = Сведения об авторах для «{$title}» недоступны.
credits-field-title = НАЗВАНИЕ
credits-field-artists = ИСПОЛНИТЕЛИ
credits-field-album = АЛЬБОМ
credits-field-released = ДАТА ВЫХОДА
credits-field-label = ЛЕЙБЛ
credits-field-isrc = ISRC
credits-field-bpm = BPM
tooltip-show-lyrics = Показать текст
tooltip-show-credits = Показать авторов
tooltip-back = Назад (правый клик: на главную)

# Listening stats (counted from the plays kept on this machine)
stats = Статистика
stats-since = Воспроизводится здесь с {$date}
stats-hours = Часы прослушивания
stats-clock = Когда вы слушаете
stats-most-played = Самые прослушиваемые
stats-explored = Самые изученные исполнители
stats-dives = Самые глубокие погружения
stats-forgotten = Забытое избранное
stats-top-artists = Топ исполнителей
stats-top-albums = Топ альбомов
stats-top-genres = Топ жанров
stats-sources = Откуда играло
stats-skipped = Чаще всего пропускаемые
stats-not-favorites = Часто слушаете, но не в избранном
stats-not-followed = Часто слушаете, но не подписаны
play-count = {$count} {$count ->
    [one] прослушивание
    [few] прослушивания
    [many] прослушиваний
   *[other] прослушиваний
}
skip-count = {$count} {$count ->
    [one] пропуск
    [few] пропуска
    [many] пропусков
   *[other] пропусков
}
