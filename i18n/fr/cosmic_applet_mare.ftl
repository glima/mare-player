# Authentification
sign-in = Se connecter avec TIDAL
sign-in-prompt = Connectez-vous pour accéder à votre musique
sign-in-title = Se connecter à TIDAL
sign-out = Se déconnecter
sign-in-button = Se connecter
open-browser = Ouvrir le navigateur
cancel = Annuler
verifying-auth = Vérification de l'authentification…
verifying-auth-wait = Veuillez patienter pendant que nous confirmons votre connexion.
login-step-browser = 1. Ouvrez la page de connexion TIDAL et connectez-vous :
login-returns-here = La connexion vous ramènera directement ici — rien à copier.
login-step-paste = 2. Le navigateur aboutit ensuite à une page qui ne se charge pas. Copiez son adresse et collez-la ici :
login-redirect-placeholder = https://tidal.com/android/login/auth?code=…
login-finish = Terminer la connexion
login-retry = Ce lien de connexion a déjà servi ou a expiré — rouvrez le navigateur et copiez la nouvelle adresse.
preparing-login = Préparation de la connexion…

# Navigation
back = Retour
search = Rechercher
settings = Paramètres

# États de chargement
loading = Chargement…
loading-albums = Chargement des albums…
loading-artist = Chargement de l'artiste…
loading-mixes = Chargement des mix…
loading-playlists = Chargement des playlists…
loading-tracks = Chargement des titres…
loading-radio-tracks = Chargement des titres radio…
loading-recommendations = Chargement…
loading-followed-artists = Chargement des artistes suivis…
searching = Recherche en cours…

# États vides
no-albums-found = Aucun album trouvé
no-mixes-found = Aucun mix trouvé
no-playlists-found = Aucune playlist trouvée
no-tracks-album = Aucun titre dans cet album
no-tracks-mix = Aucun titre dans ce mix
no-tracks-playlist = Aucun titre dans cette playlist
no-radio-tracks = Aucun titre radio trouvé
no-results = Aucun résultat trouvé
no-favorite-tracks = Aucun titre favori trouvé
no-followed-artists = Aucun artiste suivi
no-history = Aucun historique de lecture
enter-search-term = Saisissez un terme de recherche
not-signed-in = Non connecté

# Vue principale
collection = Collection
history = Historique
feed = Fil d'actualité
explore = Explorer
mixes-and-radio = Mix et radio
no-feed = Aucune activité dans le fil
no-explore = Rien à explorer pour le moment
feed-new-updates = Nouvelles mises à jour
feed-last-week = Semaine dernière
feed-last-month = Mois dernier
feed-older = Plus ancien

# En-têtes de section
albums = Albums
artists = Artistes
playlists = Playlists
videos = Vidéos
tracks = Titres
favorite-tracks = Titres favoris

# Détail de l'artiste
top-tracks = Titres populaires
discography = Discographie
popularity = Popularité : {$value}
artist-top-tracks-context = {$artist} — Titres populaires

# Détail du titre
more-albums-by = Plus d'albums de {$artist}
related-albums = Albums similaires
related-artists = Artistes similaires

# Radio du titre
track-radio = Radio de {$title}
track-radio-fallback = Radio du titre

# Libellés par défaut
fallback-track = Titre
fallback-artist = Artiste
fallback-album = Album
fallback-mix = Mix
fallback-playlist = Playlist

# Métadonnées
released = Sortie : {$year}
quality-label = Qualité : {$quality}
track-count = {$count} {$count ->
    [one] titre
   *[other] titres
}
video-count = {$count} {$count ->
    [one] vidéo
   *[other] vidéos
}
artist-count = {$count} {$count ->
    [one] artiste
   *[other] artistes
}

# Recherche
search-placeholder = Rechercher des titres, albums, artistes…
search-top = Top
load-more = Charger plus

# Débogage
debug-unoptimized = (non optimisé)

# Paramètres
audio-quality = Qualité audio
quality-description-low = Consommation de données minimale
quality-description-high = Avec perte, mais peu de données
quality-description-lossless = Qualité CD
quality-description-hires = Nécessite un abonnement incluant le streaming haute résolution
account = Compte
about = À propos
version = Version
explicit = Explicite
logging = Journalisation
logging-description = Quantité d’informations que Maré écrit dans le journal système. S’applique immédiatement.

# Historique
clear-history = Effacer l'historique
history-filter-placeholder = Filtrer l'historique…
favorite-tracks-filter-placeholder = Filtrer les titres favoris…
sort-name = A–Z
sort-date-added = Date d’ajout
sort-last-updated = Dernière mise à jour

# Changing playlists
add-to-playlist = Ajouter à une playlist
new-playlist = Nouvelle playlist
playlist-name = Nom de la playlist
playlist-private = Privée
playlist-public = Publique
create-playlist = Créer
added-to-playlist = Ajouté à { $playlist }
already-in-playlist = Déjà dans { $playlist }
delete-playlist = Supprimer la playlist
delete-playlist-confirm = Supprimer « { $playlist } » ? Cette action est irréversible.
delete = Supprimer
deleted-playlist = { $playlist } supprimée

# Updates
update-available = Maré Player { $version } est disponible
update-whats-new = Nouveautés
check-for-updates = Rechercher des mises à jour
check-for-updates-description = Une fois par lancement, demande à GitHub si une version plus récente existe.

# Info-bulles
tooltip-search = Rechercher
tooltip-settings = Paramètres
tooltip-shuffle-play = Lecture aléatoire
tooltip-reverse-order = Inverser l’ordre
tooltip-refresh = Actualiser
tooltip-previous-track = Titre précédent
tooltip-next-track = Titre suivant
tooltip-pause = Pause
tooltip-play = Lecture
tooltip-stop = Arrêter
tooltip-go-to-track-radio = Aller à la radio du titre
tooltip-share = Partager
tooltip-video-popout = Ouvrir la vidéo dans une fenêtre séparée
tooltip-video-inline = Afficher la vidéo intégrée
tooltip-add-to-favorites = Ajouter aux favoris
tooltip-remove-from-favorites = Retirer des favoris
tooltip-follow-artist = Suivre l'artiste
tooltip-unfollow-artist = Ne plus suivre l'artiste
tooltip-enable-shuffle = Activer la lecture aléatoire
tooltip-disable-shuffle = Désactiver la lecture aléatoire
tooltip-mode-normal = Mode de lecture : Normal (cliquer pour changer)
tooltip-mode-shuffle = Mode de lecture : Aléatoire (cliquer pour changer)
tooltip-mode-repeat-all = Mode de lecture : Répéter tout (cliquer pour changer)
tooltip-mode-repeat-track = Mode de lecture : Répéter le titre (cliquer pour changer)
tooltip-volume = Volume : {$percent} %

# Boutons
refresh = Actualiser

# Partage
share = Partager
share-description = Générer un lien song.link et copier dans le presse-papiers
share-track = Partager le titre : {$title}
share-album = Partager l'album : {$title}

# Libellés de contexte (utilisés pour le contexte de la file de lecture)
context-favorites = Favoris
context-history = Historique
context-search = Recherche

# Lyrics
lyrics-title = Paroles — {$title}
lyrics-title-fallback = Paroles
loading-lyrics = Chargement des paroles…
no-lyrics-available = Aucune parole disponible pour « {$title} ».
lyrics-provider = Paroles par {$provider}

# Crédits
credits-title = Crédits — {$title}
credits-title-fallback = Crédits
loading-credits = Chargement des crédits…
no-credits-available = Aucun crédit disponible pour « {$title} ».
credits-field-title = TITRE
credits-field-artists = ARTISTES
credits-field-album = ALBUM
credits-field-released = SORTIE
credits-field-label = LABEL
credits-field-isrc = ISRC
credits-field-bpm = BPM
tooltip-show-lyrics = Afficher les paroles
tooltip-show-credits = Afficher les crédits
tooltip-back = Retour (clic droit : accueil)

# Listening stats (counted from the plays kept on this machine)
stats = Statistiques
stats-since = Écouté ici depuis le {$date}
stats-hours = Heures d’écoute
stats-clock = Quand vous écoutez
stats-most-played = Les plus écoutés
stats-explored = Artistes les plus explorés
stats-dives = Plongées les plus profondes
stats-forgotten = Favoris oubliés
stats-top-artists = Artistes les plus écoutés
stats-top-albums = Albums les plus écoutés
stats-top-genres = Genres les plus écoutés
stats-sources = Écouté depuis
stats-skipped = Les plus passés
stats-not-favorites = Souvent écoutés, pas en favoris
stats-not-followed = Souvent écoutés, non suivis
play-count = {$count} {$count ->
    [one] écoute
   *[other] écoutes
}
skip-count = {$count} {$count ->
    [one] saut
   *[other] sauts
}
