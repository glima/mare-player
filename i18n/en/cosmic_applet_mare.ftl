# Authentication
sign-in = Sign in with TIDAL
sign-in-prompt = Sign in to access your music
sign-in-title = Sign in to TIDAL
sign-out = Sign Out
sign-in-button = Sign In
open-browser = Open Browser
cancel = Cancel
verifying-auth = Verifying authentication...
verifying-auth-wait = Please wait while we confirm your login.
login-step-browser = 1. Open the TIDAL login page and sign in:
login-returns-here = Signing in will bring you straight back here — nothing to copy.
login-step-paste = 2. The browser then lands on a page that fails to load. Copy its address and paste it here:
login-redirect-placeholder = https://tidal.com/android/login/auth?code=…
login-finish = Finish Sign In
login-retry = That sign-in link was already used or has expired — open the browser again and copy the new address.
preparing-login = Preparing login...

# Navigation
back = Back
search = Search
settings = Settings

# Loading states
loading = Loading...
loading-albums = Loading albums...
loading-artist = Loading artist...
loading-mixes = Loading mixes...
loading-playlists = Loading playlists...
loading-tracks = Loading tracks...
loading-radio-tracks = Loading radio tracks...
loading-recommendations = Loading…
loading-followed-artists = Loading followed artists...
searching = Searching...

# Empty states
no-albums-found = No albums found
no-mixes-found = No mixes found
no-playlists-found = No playlists found
no-tracks-album = No tracks in this album
no-tracks-mix = No tracks in this mix
no-tracks-playlist = No tracks in this playlist
no-radio-tracks = No radio tracks found
no-results = No results found
no-favorite-tracks = No favorite tracks found
no-followed-artists = No followed artists
no-history = No play history yet
enter-search-term = Enter a search term
not-signed-in = Not signed in

# Main view
collection = Collection
history = History
feed = Feed
explore = Explore
mixes-and-radio = Mixes & Radio
no-feed = No feed activities
no-explore = Nothing to explore right now
feed-new-updates = New Updates
feed-last-week = Last Week
feed-last-month = Last Month
feed-older = Older

# Section headers
albums = Albums
artists = Artists
playlists = Playlists
videos = Videos
tracks = Tracks
favorite-tracks = Favorite Tracks

# Artist detail
top-tracks = Top Tracks
discography = Discography
popularity = Popularity: {$value}
artist-top-tracks-context = {$artist} — Top Tracks

# Track detail
more-albums-by = More Albums by {$artist}
related-albums = Related Albums
related-artists = Related Artists

# Track radio
track-radio = {$title} Radio
track-radio-fallback = Track Radio

# Lyrics
lyrics-title = Lyrics — {$title}
lyrics-title-fallback = Lyrics
loading-lyrics = Loading lyrics…
no-lyrics-available = No lyrics available for “{$title}”.
lyrics-provider = Lyrics by {$provider}

# Credits
credits-title = Credits — {$title}
credits-title-fallback = Credits
loading-credits = Loading credits…
no-credits-available = No credits available for “{$title}”.
credits-field-title = TITLE
credits-field-artists = ARTISTS
credits-field-album = ALBUM
credits-field-released = RELEASED
credits-field-label = LABEL
credits-field-isrc = ISRC
credits-field-bpm = BPM

# Fallback labels
fallback-track = Track
fallback-artist = Artist
fallback-album = Album
fallback-mix = Mix
fallback-playlist = Playlist

# Metadata
released = Released: {$year}
quality-label = Quality: {$quality}
track-count = {$count} {$count ->
    [one] track
   *[other] tracks
}
video-count = {$count} {$count ->
    [one] video
   *[other] videos
}
artist-count = {$count} {$count ->
    [one] artist
   *[other] artists
}

# Search
search-placeholder = Search tracks, albums, artists...
search-top = Top
load-more = Load more

# Debug
debug-unoptimized = (unoptimized)

# Settings
audio-quality = Audio Quality
quality-description-low = Smallest data use
quality-description-high = Lossy, but light on data
quality-description-lossless = CD quality
quality-description-hires = Needs a subscription tier that includes hi-res streaming
account = Account
about = About
version = Version
explicit = Explicit
logging = Logging
logging-description = How much Maré writes to the system journal. Applies immediately.

# History
clear-history = Clear History
history-filter-placeholder = Filter history…
favorite-tracks-filter-placeholder = Filter favorite tracks…
sort-name = A–Z
sort-date-added = Date added
sort-last-updated = Last updated

# Changing playlists
add-to-playlist = Add to playlist
new-playlist = New playlist
playlist-name = Playlist name
playlist-private = Private
playlist-public = Public
create-playlist = Create
added-to-playlist = Added to { $playlist }
already-in-playlist = Already in { $playlist }
delete-playlist = Delete playlist
delete-playlist-confirm = Delete “{ $playlist }”? This can’t be undone.
delete = Delete
deleted-playlist = Deleted { $playlist }

# Updates
update-available = Maré Player { $version } is available
update-whats-new = What’s new
check-for-updates = Check for updates
check-for-updates-description = Once per run, asks GitHub whether a newer release is out.

# Tooltips
tooltip-search = Search
tooltip-settings = Settings
tooltip-shuffle-play = Shuffle play
tooltip-reverse-order = Reverse order
tooltip-refresh = Refresh
tooltip-previous-track = Previous track
tooltip-next-track = Next track
tooltip-pause = Pause
tooltip-play = Play
tooltip-stop = Stop
tooltip-go-to-track-radio = Go to track radio
tooltip-show-lyrics = Show lyrics
tooltip-show-credits = Show credits
tooltip-back = Back — right-click for home
tooltip-share = Share
tooltip-video-popout = Open video in a separate window
tooltip-video-inline = Show video inline
tooltip-add-to-favorites = Add to favorites
tooltip-remove-from-favorites = Remove from favorites
tooltip-follow-artist = Follow artist
tooltip-unfollow-artist = Unfollow artist
tooltip-enable-shuffle = Enable shuffle
tooltip-disable-shuffle = Disable shuffle
tooltip-mode-normal = Playback mode: Normal (click to cycle)
tooltip-mode-shuffle = Playback mode: Shuffle (click to cycle)
tooltip-mode-repeat-all = Playback mode: Repeat All (click to cycle)
tooltip-mode-repeat-track = Playback mode: Repeat Track (click to cycle)
tooltip-volume = Volume: {$percent}%

# Buttons
refresh = Refresh

# Share
share = Share
share-description = Generate a song.link URL and copy to clipboard
share-track = Share Track: {$title}
share-album = Share Album: {$title}

# Context labels (used for playback queue context)
context-favorites = Favorites
context-history = History
context-search = Search

# Listening stats (counted from the plays kept on this machine)
stats = Stats
stats-since = Played here since {$date}
stats-hours = Hours listened
stats-clock = When you listen
stats-most-played = Most played
stats-explored = Most explored artists
stats-dives = Deepest dives
stats-forgotten = Forgotten favorites
stats-top-artists = Top artists
stats-top-albums = Top albums
stats-top-genres = Top genres
stats-sources = Played from
stats-skipped = Most skipped
stats-not-favorites = Played often, not in favorites
stats-not-followed = Played often, not followed
play-count = {$count} {$count ->
    [one] play
   *[other] plays
}
skip-count = {$count} {$count ->
    [one] skip
   *[other] skips
}
