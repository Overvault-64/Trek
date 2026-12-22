## Sending a message

composer-plan-off-to-send-this = { $why } Disattiva Piano per inviarlo.
composer-consult-refused = Impossibile consultare: { $why }.
composer-edit-while-running = Ferma il turno in corso per inviare il messaggio modificato.
composer-edit-too-late = Quel messaggio non si può più modificare.
composer-arena-too-few = A un’arena servono almeno due proposte: scegli un altro modello che ne prepari una.
composer-arena-too-many = Un’arena raccoglie al massimo { $most } proposte, tutte insieme: togline { $extra }.
composer-arena-no-judge = A un’arena serve un giudice su un modello diverso da quello del thread, e non ce n’è nessuno disponibile.
composer-consult-unknown = Nessun modello «{ $query }» da consultare.
composer-arena-name-up-to = Un’arena raccoglie al massimo { $most } proposte, tutte insieme: indica al massimo { $most } modelli.
composer-consult-name-one = Indica un modello da consultare: /consult sol high: la tua domanda

## A turn Trek's closing cut off

composer-was-waiting = Ti aspettava quando Trek è stato chiuso
composer-question-gone = La sua domanda è andata persa con la chiusura di Trek. Chiedi di nuovo per riaverla.
composer-edit-message = Modifica messaggio
composer-ask-again = Chiedi di nuovo
composer-dismiss = Ignora

## Editing a sent message

composer-restore-machine-away = Il suo computer non è connesso.
composer-restore-files = Ripristina file
composer-restore-unchanged = I file sono come quando questo messaggio è stato inviato la prima volta.
composer-restore-checking = Ricerca dei file modificati in corso…
composer-restore-unchecked = Impossibile controllare i file: { $why }
composer-restore-tip = Riporta i file com’erano quando questo messaggio è stato inviato la prima volta:
composer-restore-deletes = elimina { $path }
composer-restore-brings-back = ripristina { $path }
composer-restore-reverts = annulla le modifiche a { $path }
composer-restore-more = { $count ->
    [one] e un altro
   *[other] e altri { $count }
}
composer-restore-count = { $n ->
    [one] Ripristina { $n } file
   *[other] Ripristina { $n } file
}
composer-editing = Modifica del messaggio · Esc per annullare
composer-edit-cancel = Annulla modifica

## The chips above it

composer-pr-creating = Creazione della PR in corso
composer-pr-create = Crea PR
composer-changes-spoken = { $count ->
    [one] { $count } file modificato
   *[other] { $count } file modificati
}
composer-changes = { $count } file

## A usage limit

composer-limit-clock = { $clock } (tra { $countdown })
composer-limit-reset = Limite di utilizzo azzerato
composer-limit-wrapped = Concluso prima del limite
composer-limit-reached = Limite di utilizzo raggiunto
composer-limit-resumes = Riprende: { $when }
composer-limit-resets = Si azzera: { $when }
composer-limit-ready = Pronto a continuare
composer-limit-continue = Continua su { $account }
composer-limit-continue-tip = Continua subito lì in una nuova sessione, da un riepilogo di questo thread
composer-limit-resume = Riprendi all’azzeramento
composer-snooze = Rimanda
composer-snooze-until-reset = Rimanda all’azzeramento
composer-switch = Cambia…
composer-switch-agent = Cambia agente…
composer-queued-for-reset = Parte quando il limite si azzera
composer-queued-for-retry = Parte quando riprovi
composer-images = { $count ->
    [one] { $count } immagine
   *[other] { $count } immagini
}
composer-move-up = Sposta su
composer-move-down = Sposta giù
composer-limit-unqueue = Non inviare all’azzeramento

## No connection

composer-offline = Offline
composer-offline-now = Nuovo tentativo in corso
composer-offline-seconds = Nuovo tentativo tra { $seconds } s
composer-offline-minutes = Nuovo tentativo tra { $minutes } min
composer-offline-queued = { $count } in attesa di invio
composer-offline-tries = { $count ->
    [one] { $count } tentativo finora
   *[other] { $count } tentativi finora
}
composer-offline-try-now = Riprova ora
composer-stop = Ferma
composer-offline-stop-tip = Lascia il turno al punto in cui si è fermato

## Dictation

composer-dictation-ended = Dettatura terminata.
composer-listening = In ascolto…
composer-dictate = Detta
composer-dictate-windows = Detta con il riconoscimento vocale online di Windows
composer-dictate-system = Premi Win+H per dettare
composer-dictation-starting = Avvio della dettatura in corso…
composer-dictation-discard = Scarta (esc)
composer-dictation-getting-ready = Preparazione in corso…
composer-dictation-finishing = Conclusione in corso…
composer-dictation-insert = Inserisci il testo (↩)

## The + menu and what it attaches

composer-attach = Allega
composer-attach-photos-videos = Foto e video…
composer-attach-files = File…
composer-attach-photos-files = Aggiungi foto e file
composer-attach-folder = Aggiungi cartella
composer-from-paper = Da Paper: { $selection }
composer-snapshot-failed = Impossibile allegare lo screenshot: { $why }.
composer-snipping-tool-failed = Impossibile aprire lo strumento di cattura: { $why }.
composer-snapshot-timed-out = Nessuna selezione in un minuto, quindi nessuno screenshot è stato allegato. Premi ⌘⇧S per riprovare.
composer-snapshot-impossible = Trek non può catturare screenshot in questa sessione: nessun portale per gli screenshot risponde sul bus di sessione (xdg-desktop-portal, quello di GNOME e KDE) e non c’è un server X di cui leggere lo schermo.
composer-snapshot-pick = Seleziona un’area… ⌘⇧S per annullare
composer-snapshot = Cattura uno screenshot
composer-snapshot-window = Screenshot di una finestra
composer-snapshot-area = Screenshot di un’area
composer-snapshot-screen = Screenshot dello schermo
composer-paper-selection = Selezione di Paper
composer-mention-file = Menziona un file
composer-use-skill = Usa una skill
composer-run-command = Esegui un comando
composer-restate = Prima riformula
composer-restate-note = L’agente ripete a parole sue ciò che hai chiesto prima di iniziare

## Consulting other models

composer-consult-others = Consulta altri modelli
composer-consult-clear = Svuota
composer-consult-pinned = Valgono per ogni messaggio: fai clic per toglierli dopo l’invio
composer-consult-pin = Mantienili anche per i prossimi messaggi
composer-consult-advise-note = Esaminano e suggeriscono. Decide { $agent }.
composer-consult-discuss-note = { $agent } ne discute con loro finché non sono d’accordo (al massimo { $rounds } giri).
composer-consult-arena-note = { $agent } inquadra il problema. Ognuno prepara una proposta da solo. Un modello di un’altra famiglia le giudica alla cieca. { $agent } fa una sintesi del meglio.
composer-consult-arena-note-any = { $agent } inquadra il problema. Ognuno prepara una proposta da solo. Un altro modello le giudica alla cieca. { $agent } fa una sintesi del meglio.
composer-consult-arena-full = { $note } Al massimo { $most } proposte.
composer-consult-no-judge = Nessun altro modello disponibile
composer-consult-judge = Giudice
composer-consult-advise = Consiglio
composer-consult-discuss = Discussione
composer-consult-arena = Arena
composer-consult-implement = Poi implementa
composer-consult-report = Solo resoconto
composer-consult-no-judges = Nessun altro modello disponibile come giudice.
composer-consult-tip = Fai consultare altri modelli prima della risposta
composer-consulting = Da consultare: { $models }
composer-consulting-pinned = Da consultare: { $models } · per ogni messaggio
composer-consult-refused-tip = Impossibile consultare: { $why }
composer-consult = Consulta

## Where a new thread runs

composer-place-worktree = Nuovo worktree
composer-place-local = Locale
composer-place-title = Il nuovo thread lavora in
composer-place-local-option = Locale: la cartella del progetto
composer-place-worktree-option = Nuovo worktree: con un branch tutto suo
composer-place-no-branch = La cartella del progetto non è su un branch da cui partire.
composer-place-no-commits = Il repository non ha commit da cui partire.
composer-worktree-tip = Lavora in un worktree tutto suo: { $path }
composer-worktree = Worktree
composer-place-local-tip = Lavora su { -this-computer }, nella cartella del progetto
composer-worktree-base = da { $base }
composer-worktree-from = da
composer-worktree-base-tip = Il branch del worktree parte da quello della cartella del progetto
composer-detached-head = HEAD scollegato
composer-branch-changed = { $changed ->
    [one] { $changed } modificato
   *[other] { $changed } modificati
}
composer-branch-changed-ahead = { $changed ->
    [one] { $changed } modificato
   *[other] { $changed } modificati
} · ↑{ $ahead }
composer-branch-switch = Cambia branch
composer-branch-new = Nuovo branch…
composer-branch-taken = { $branch }  (in un altro worktree)
composer-branch-default = { $branch }  (predefinito)
composer-source-control = Controllo del codice sorgente
composer-not-git = Non è un repository Git
composer-worktree-missing = Worktree mancante
composer-worktree-missing-note = La cartella di { $branch } non c’è più. I messaggi aspettano che il thread abbia di nuovo una cartella.
composer-worktree-recreate = Ricrea dal branch
composer-worktree-run-local = Lavora nella cartella del progetto
composer-worktree-creating = Creazione del worktree in corso…
composer-folder-shared = Anche un altro thread sta modificando questa cartella
composer-folder-use-worktree = Usa un worktree la prossima volta

## Its buttons and pills

composer-awaiting-plan = Piano da rivedere
composer-awaiting-plan-note = In attesa che tu approvi il piano
composer-awaiting-question = Una domanda per te
composer-awaiting-question-note = In attesa della tua risposta
composer-awaiting-secret = Segreto richiesto
composer-awaiting-secret-note = In attesa di un segreto
composer-awaiting-approval = Serve il tuo sì
composer-awaiting-approval-note = In attesa della tua approvazione
composer-awaiting-tip = { $waiting } · ⌘. ferma il turno
composer-stop-tip = Ferma ⌘. · { $hint }
composer-agent-updating = Aggiornamento di { $name } in corso. I messaggi partono quando finisce.
composer-message = Messaggio
composer-restate-tip = L’agente ripete a parole sue ciò che hai chiesto prima di fare qualsiasi cosa. Fai clic per disattivare.
composer-plan-off-to-send = { $why } Disattiva Piano per inviare.
composer-plan-on-tip = Modalità piano attiva: l’agente pianifica prima di modificare qualsiasi cosa (⇧⇥)
composer-plan-tip = Modalità piano: l’agente pianifica prima di modificare qualsiasi cosa (⇧⇥)
composer-plan = Piano
composer-aside-tip = Chiedilo a parte: una chat laterale risponde senza svelare la soluzione della domanda in corso
composer-aside = A parte
composer-terminal-hide-tip = Nascondi il terminale (⌃`)
composer-terminal-show-tip = Un terminale sotto la chat (⌃`)

## What it says while empty

composer-placeholder-session = Pensa ad alta voce, fai una domanda o di’ dove ti blocchi
composer-placeholder = Chiedi o crea · / comandi · @ file
composer-placeholder-steer = Guida il turno in corso · ⌥↩ mette in coda per dopo
composer-placeholder-queue = Metti in coda il prossimo messaggio · ⌥↩ guida il turno in corso
composer-placeholder-declines = Rispondi per rifiutare e dire perché
composer-placeholder-keeps-planning = Rispondi per continuare a pianificare e dire cosa cambiare
composer-placeholder-secret = Il segreto va nella scheda qui sopra, non qui
composer-placeholder-answers = Scrivi la tua risposta alla prima domanda
composer-study-learn = Cosa vuoi imparare? Si parte da ciò che sai già
composer-study-practice = Su cosa vuoi esercitarti? I problemi si adattano a come lavori
composer-study-quiz = Che argomento copre il quiz? Allega una vecchia prova per seguirne lo stile
composer-study-solve = Quale problema vuoi risolvere? Incollalo o allega una foto
composer-study-research = A quale domanda deve rispondere la ricerca?
composer-study-read = Allega un documento, poi di’ cosa vuoi ricavarne
composer-study-book = Cosa deve insegnare il libro, e a chi si rivolge?
composer-study-lesson = Cosa deve spiegare la lezione?

## What each kind of study session does

composer-study-learn-tip = Scopre cosa sai già e insegna il resto passo dopo passo
composer-study-practice-tip = Problemi che si adattano a come lavori, con suggerimenti quando ti blocchi
composer-study-quiz-tip = Una serie di domande su un argomento, o nello stile di una vecchia prova che alleghi
composer-study-solve-tip = Affronta un problema con passaggi verificati e fonti
composer-study-research-tip = Un resoconto con le fonti o nuove idee su una domanda
composer-study-read-tip = Leggi il tuo documento con il tutor accanto, che cita le pagine
composer-study-book-tip = Un libro a capitoli con quiz e dimostrazioni da seguire
composer-study-lesson-tip = Una lezione narrata in video o audio

## What sending does: the send button's tooltip

composer-send-tip = Invia { $send } · Nuova riga { $line }
composer-steers = { $send } guida il turno in corso · ⌥↩ mette in coda per dopo
composer-queues = { $send } mette in coda per dopo il turno · ⌥↩ lo guida subito
composer-reply-secret = Il segreto va nella scheda qui sopra
composer-reply-answers = { $send } risponde alla prima domanda
composer-reply-declines-or-queues = { $send } rifiuta la scheda e invia questo · ⌥↩ mette in coda per dopo il turno
composer-reply-declines = { $send } rifiuta la scheda e invia questo

## A pull request's failing checks

composer-checks-still-failing = La CI fallisce ancora
composer-checks-failed = CI non riuscita
composer-checks-reading = Lettura del log in corso…
composer-checks-open = Vedi su GitHub

## The chip that compacts a thread

composer-compact-spoken = Compatta la conversazione
composer-compact = Compatta

## The chip while Muse can message a thread

composer-muse = Muse può scrivere
composer-muse-end = Fai tornare Muse a chiederti conferma

## Which computer a thread is on

composer-on-this-computer = Su { -this-computer }
composer-machine-title = Il nuovo thread lavora su
composer-machine-add = Aggiungi a un altro computer…
composer-machine-reconnecting = riconnessione in corso…

## Attachments on their way to another computer

composer-upload-packing = Preparazione di una cartella da inviare a { $machine }…
composer-upload-sending = Invio di { $count } file a { $machine } · { $sent } di { $total }
composer-upload-too-big = { $name } è troppo grande per inviarlo a { $machine }: il limite per ogni file è { $limit }.
composer-upload-failed = Impossibile inviare { $name } a { $machine }: { $why }
composer-upload-dropped = Impossibile inviare { $name } a { $machine }: la connessione è caduta. Invia di nuovo quando torna.

## The model menu

composer-model-fast = Veloce
composer-model-effort = Ragionamento
composer-model-account = Account
composer-account-note = Un altro account continua in una nuova sessione, da un riepilogo di questo thread.
composer-model-search = Cerca modelli
composer-models-favorite = Modelli preferiti
composer-models-through = Modelli tramite { $agent }
composer-model-use = Usa «{ $model }»
composer-model-favorites = Preferiti
composer-models-loading = Caricamento dei modelli in corso…
composer-models-no-favorites = Passa il puntatore su un modello e premi la stella per tenerlo qui.
composer-models-no-match = Nessun modello corrisponde.
composer-models-none-key = Nessun modello ricevuto da { $name }. Controlla la sua chiave.
composer-models-unlisted = { $agent } non ha ancora elencato i suoi modelli.
composer-models-none-running = Nessun modello ricevuto da { $name }. È in esecuzione?
composer-models-none-ollama = Ancora nessun modello. In un terminale: ollama pull qwen3-coder
composer-models-none-lm-studio = Ancora nessun modello. In { $name }, scaricane uno e lascia attivo il server.
composer-models-none-file = Ancora nessun modello. Avvia { $name } con il file di un modello.

## How much of the context is used

composer-context = Contesto { $percent }% · { $used } su { $window }

## How much the agent may do without asking

composer-full-access-locked = Bloccato su { $name }. Solo { $name } può sbloccarlo, nelle sue Impostazioni → { settings-page-permissions }: niente che lo raggiunga dalla rete può farlo. Da qui puoi scegliere al massimo { palette-auto }.
composer-full-access-off = Attivalo in Impostazioni → { settings-page-permissions } per usarlo.

## The lists of files, skills and commands

composer-files-no-project = Apri un progetto per menzionarne i file
composer-files-indexing = Indicizzazione dei file del progetto in corso…
composer-files-no-match = Nessun file corrispondente
composer-skills-no-match = Nessuna skill corrispondente
composer-commands-no-match = Nessun comando corrispondente

## The suggested end of a message

composer-suggestion-accept = Premi Tab per accettare
composer-suggestion-spoken = Suggerimento: { $text } Tab per accettare.

## Messages waiting for the turn to end

composer-files = { $count } file
composer-queued-from = Da { $name }
composer-send-now = Invia ora
composer-steer-now-tip = Ferma ciò che sta aspettando e fagli leggere questo
composer-queued-editing = In modifica · Esc per annullare

## Moving a thread to another agent

composer-switch-next = Il prossimo messaggio passa a { $agent }
composer-switch-next-stops = Il prossimo messaggio ferma il turno e passa a { $agent }
composer-switch-your-next = Il tuo prossimo messaggio passa a { $agent }.
composer-switch-goes-along = Porta con sé la conversazione fin qui.
composer-switch-stops-turn = Ferma questo turno e porta con sé la conversazione fin qui.
composer-switch-stay = Resta
composer-switch-stay-on = Resta su { $from }
composer-switch-tokens = { $tokens } token
composer-switch-preview-tip = Vedi cosa accompagna il tuo prossimo messaggio
composer-switch-preview = Accompagna il tuo prossimo messaggio
composer-switch-size = { $tokens } token su { $budget }

## How dictation goes

composer-dictation-preparing = Preparazione della dettatura in corso…
composer-dictation-downloading = Preparazione della dettatura: { $done } di { $total } MB
composer-dictation-stopped = Dettatura interrotta: { $why }
composer-dictation-background = La dettatura si è interrotta quando la finestra è passata in secondo piano.
composer-dictation-nothing = Non ho sentito nulla.

## Attaching files and pictures

attachment-failed = Impossibile allegare { $label }: { $why }.
attachments-failed = Impossibile allegare { $count } immagini ({ $names }): { $why }.
attachment-names = { $first }, { $second } e { $count ->
    [one] un’altra
   *[other] altre { $count }
}
attachment-svg = l’SVG non è supportato, incolla un PNG o un JPEG
attachment-folder-not-made = non è stato possibile creare { $folder }
attachment-not-written = non è stato possibile scrivere { $path }
attachment-unreadable = non è stato possibile leggerne i dati
attachment-not-converted = non è stato possibile convertirla in PNG
attachment-heif = Windows legge le foto HEIC solo con le Estensioni per immagini HEIF del Microsoft Store
attachment-too-big-to-read = pesa { $size } e Trek non riesce a leggerla per ridurla
attachment-still-too-big = pesa ancora più di { $size } dopo la riduzione
attachment-not-reduced = non è stato possibile ridurla
attachment-pasted-image = l’immagine incollata
attachment-bytes = { $count } byte
attachment-folder = Cartella
attachment-not-found = Non trovato

## An image shown large

preview-copied = Immagine copiata
preview-not-copied = Impossibile copiare l’immagine: { $why }
preview-position = { $index } di { $count }
preview-previous-tip = Precedente (←)
preview-next-tip = Successiva (→)
preview-copy-tip = Copia immagine (⌘C)
preview-remove-tip = Rimuovi dal messaggio (⌘⌫)
preview-close-tip = Chiudi (Esc)
