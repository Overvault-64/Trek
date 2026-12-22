## Taking back, forking, snoozing and deleting a machine's thread

machine-refused = Impossibile { $what } su { $name }: { $why }
machine-needs-version = Per { $what } da qui, { $name } richiede Trek { $since } o successivo.
machine-needs-newer = Per { $what } da qui, { $name } richiede una versione più recente di Trek.
machine-preview-needs-newer = { $name } richiede una versione più recente di Trek per dire quali file ripristinerebbe, quindi i file restano come sono.
machine-no-checkpoint = { $name } non ha un checkpoint dei file.
machine-preview-unexpected = Impossibile controllare i file su { $name }: risposta inattesa ({ $reply })
machine-fork-no-turn = Non c’è ancora un turno concluso da cui creare una diramazione. Apri il thread e riprova quando ha risposto.
machine-fork-unnamed = La diramazione è stata creata, ma il suo computer non ha detto quale thread è.
machine-fork-not-seen = La diramazione è stata creata, ma qui non è ancora comparsa. La trovi nell’elenco del computer.
machine-delete-title = Eliminare «{ $title }» su { $name }?

## What a machine was asked: a verb inside machine-refused, machine-needs-version and machine-needs-newer

machine-do-check-files = controllare i file
machine-do-undo-turn = annullare il turno
machine-do-rewind = tornare indietro
machine-do-retry = riprovare
machine-do-resend = inviare il messaggio modificato
machine-do-fork = creare una diramazione del thread
machine-do-snooze = rimandare i suoi thread
machine-do-delete-threads = eliminare i suoi thread
machine-do-delete-thread = eliminare il thread
machine-do-send = inviare il messaggio
machine-do-send-now = inviarlo subito
machine-do-stop = interromperlo
machine-do-answer = rispondere
machine-do-change = modificarlo
machine-do-thread-action = farlo
machine-do-merge = unire la pull request
machine-do-resolve = far risolvere i conflitti
machine-do-rerun = rieseguire i controlli
machine-do-send-failed-checks = inviare i controlli non riusciti
machine-do-dismiss-failed-checks = ignorare i controlli non riusciti
machine-do-stop-sub-agent = interrompere il subagente
machine-do-message-sub-agent = inviare un messaggio al subagente

## Whether a machine can be reached

machine-place = { $project } su { $machine }
machine-not-connected = { $name } non è connesso.
machine-offline = { $name } è offline. Riprova quando torna.
machine-not-paired = Quel computer non è più abbinato.
machine-offline-since = Offline, ultima connessione: { $when }
machine-connecting = Connessione in corso…
machine-stopped = Connessione non riuscita: { $why }. Scegli «{ mobile-machine-forget }» e abbinalo di nuovo.
machine-local-only-account = { $name } è raggiungibile solo sulla sua rete locale. Per raggiungerlo da ovunque, installaci Tailscale con l’account { $account }, lo stesso di { $this }.
machine-local-only = { $name } è raggiungibile solo sulla sua rete locale. Per raggiungerlo da ovunque, installaci Tailscale con lo stesso account di { $this }.
machine-local-only-both = { $name } è raggiungibile solo sulla sua rete locale. Per raggiungerlo da ovunque, installa Tailscale lì e su { $this }, con lo stesso account.
machine-tailscale-off = { $name } è nella tua tailnet, ma Tailscale non è attivo su { $this }. Attivalo per raggiungere { $name } da qui.
machine-tailnet-offline = { $name } è offline nella tua tailnet: potrebbe essere in stop o spento, oppure lì Tailscale non è attivo.

## Why a connection to a machine ended: { $why } inside other messages

machine-stop-unpaired = questo computer non è più abbinato a quello: { $why }
machine-stop-pairing = abbinamento non riuscito: { $why }
machine-stop-certificate = il certificato del computer è cambiato (previsto { $expected }, ricevuto { $seen })
machine-stop-protocol = i due computer usano versioni diverse del protocollo: { $why }
machine-stop-protocol-versions = questo Trek usa il protocollo { $here }, l’altro { $there }
machine-stop-closed = connessione chiusa

## Why a request to a machine failed: { $why } inside other messages

machine-error-dropped = la connessione è caduta prima della risposta
machine-error-stopped = la connessione è terminata: { $why }
machine-error-too-large = { $bytes } byte sono troppi per un solo messaggio
machine-error-unexpected = risposta inattesa: { $reply }
machine-error-fingerprint = L’impronta digitale deve essere uno SHA-256, 64 caratteri esadecimali
machine-error-no-address = Nessun indirizzo a cui connettersi
machine-error-unreadable = impossibile leggere { $path }: { $why }
machine-error-changed = { $path } è cambiato durante l’invio: { $why }
machine-error-kept-nowhere = il computer ha salvato il file ma non ha detto dove
machine-error-not-in = il computer ha ricevuto tutti i byte ma non ha confermato il file

## Starting a thread on a machine, and what's sent with a message

machine-lacks-project = { $project } non è ancora su { $machine }. Scegli «{ composer-machine-add }» per clonarlo lì.
machine-start-unexpected = { $machine } non ha avviato il thread ({ $reply })
machine-start-failed = Impossibile avviare il thread su { $machine }: { $why }
machine-picture-not-sent = Impossibile inviare { $name } a { $machine }.
machine-pictures-not-sent = Impossibile inviare { $count } immagini a { $machine }.
machine-files-needs-version = Per ricevere file, { $name } richiede Trek { $since } o successivo. Aggiorna Trek lì o avvia il thread su { -this-computer }.
machine-file-gone = { $file } non esiste più. Rimuovilo e allegalo di nuovo.
machine-file-too-big = { $file } è di { $size }: a { $machine } si possono inviare file fino a { $limit }.
machine-folder-empty = { $folder } non ha file da inviare a { $machine } (quelli ignorati da git restano qui).
machine-folder-too-big = { $folder } è di { $size }: a { $machine } si possono inviare cartelle fino a { $limit }.
machine-folder-too-many = { $folder } ha più di { $count } file: troppi da inviare a { $machine } in una volta.
machine-folder-unreadable = Nessun file di { $folder } è leggibile, quindi la cartella non è stata inviata a { $machine }. Controllane i permessi.
machine-folder-failed = Impossibile preparare { $folder } per l’invio a { $machine }: { $why }
machine-folder-skipped = { $count ->
    [one] { $count } file o cartella in { $folder } non è leggibile ed è stato escluso.
   *[other] { $count } file o cartelle in { $folder } non sono leggibili e sono stati esclusi.
}

## A machine's pictures and files, shown here

machine-other = un altro computer
machine-file-coming = { $name } · { $got } di { $total } da { $machine }
machine-file-getting = { $name } · download da { $machine } in corso…
machine-file-get = { $name } · { $size } · Scarica da { $machine }
machine-file-held = È troppo grande per il download automatico
machine-file-silent = Download non riuscito.
machine-file-disconnected = Quel computer non è più connesso a questo.
machine-file-needs-newer = Per mostrarlo qui, { $name } richiede una versione più recente di Trek
machine-file-offline = { $name } è offline
machine-file-no-room = Impossibile preparare la cartella dei download: { $why }
machine-file-no-answer = { $name } non ha risposto
machine-file-lost = Connessione a { $name } interrotta
machine-file-not-found = Non trovato su { $name }
machine-file-unexpected = { $name } ha inviato qualcosa di diverso da quanto richiesto
machine-file-over-limit = È di { $size }: da { $machine } si aprono file fino a { $limit }
machine-file-changed = È cambiato durante il download
machine-file-unwritten = Impossibile salvarlo qui: { $why }
machine-image-from = Da { $machine }…
machine-image = Immagine
machine-images-not-kept = Non è stato possibile copiare qui tutte le immagini: allegale di nuovo
machine-images-not-come = { $count ->
    [one] Un’immagine non è ancora arrivata, quindi non è allegata
   *[other] Alcune immagini non sono ancora arrivate, quindi non sono allegate
}
machine-link-elsewhere = Quel link si apre in Trek su { $machine }

## Adding a machine

machine-pair-address-hint = 192.168.1.20 o studio.local
machine-pair-fingerprint-hint = 64 caratteri esadecimali
machine-pair-address = Indirizzo
machine-pair-fingerprint = Impronta digitale (intera, come nel link)
machine-pair-link = Link di abbinamento
machine-pair-title = Aggiungi un computer
machine-pair-how = Sull’altro computer, apri Impostazioni › { settings-page-mobile }, consenti ai telefoni di connettersi e scegli «{ mobile-pair-show }». Copia il link sotto «{ mobile-pair-machine }» e incollalo qui. I thread che avvii lì compaiono poi anche qui, nella sidebar, sotto il suo nome. Puoi anche abbinare { -this-computer } a sé stesso.
machine-pair-typed = Indirizzo e codice
machine-pairing = Abbinamento in corso…
machine-pair-done = Abbinamento con { $name } riuscito
machine-pair-closed = la connessione è stata chiusa
machine-pair-no-answer = Nessuna risposta da { $address }. Lì «{ mobile-connect }» di Trek è attivo, e { -this-computer } è sulla stessa rete o tailnet?
machine-link-not-one = Non è un link di abbinamento: inizia con trek://pair?
machine-link-no-address = Il link non indica un indirizzo (host=)
machine-link-no-code = Il link non ha un codice di abbinamento (code=)
machine-link-no-fingerprint = Il link non ha un’impronta digitale (fp=): il server dell’altro computer è senza TLS
machine-pair-type-address = Inserisci l’indirizzo dell’altro computer
machine-pair-type-code = Inserisci il codice di abbinamento mostrato sull’altro computer
machine-pair-fingerprint-short = Questa è l’impronta digitale breve, per i telefoni. Per un computer serve quella intera: copia il link di abbinamento, che la contiene
machine-pair-fingerprint-wrong = L’impronta digitale è di 64 caratteri esadecimali (è nel link di abbinamento)

## Cloning a project to another machine

machine-clone-ignored-looking = Ricerca dei file ignorati in corso…
machine-clone-ignored-failed = Impossibile elencare i file ignorati: { $why }
machine-clone-ignored-none = Nessun file ignorato da git da copiare.
machine-clone-ignored-ticked = { $ticked } di { $count } selezionati, { $size }. Le cartelle ignorate per intero (node_modules, target) non vengono copiate.
machine-clone-title = Aggiungi a un altro computer
machine-clone-none-paired = Qui nessun computer è ancora abbinato a Trek. Abbinane uno in Impostazioni › { settings-page-mobile }, poi torna qui.
machine-clone-open-page = Apri { settings-page-mobile }
machine-clone-origin-reading = Lettura del remote origin in corso…
machine-clone-no-origin = Questo progetto non ha un remote origin da cui clonarlo. Prima fai il push dove l’altro computer possa raggiungerlo.
machine-clone-cloning = Clonazione in corso…
machine-clone-copying = { $files ->
    [one] Copia di { $files } file ignorato in corso…
   *[other] Copia di { $files } file ignorati in corso…
}
machine-clone-failed = Clonazione non riuscita
machine-clone-note = Trek clona lì il progetto con git, copia i file ignorati da git che selezioni (come un .env) e avvia lì il tuo thread.
machine-clone-from = Da
machine-clone-over = Tramite
machine-clone-to = A
machine-clone-folder = Cartella su { $machine }
machine-clone-folder-unnamed = Cartella di destinazione
machine-clone-ignored = Copia i file ignorati
machine-clone-submit = Clona su { $machine }
machine-clone-submit-unnamed = Clona
machine-clone-offline = { $name } (offline)
machine-clone-url-refused = Clona da un URL https://, ssh://, git:// o utente@host:percorso
machine-clone-folder-refused = La cartella deve avere un percorso assoluto o sotto ~/, senza ..
machine-clone-unnamed = Il progetto deve avere un nome
machine-clone-not-a-file = { $path } non è un file
machine-clone-unread = Clonazione riuscita, ma è impossibile leggere i file ignorati: { $why }
machine-clone-not-copied = Clonazione riuscita, ma la copia dei file ignorati non è riuscita: { $why }
machine-clone-forgotten = Quel computer è stato dimenticato qui prima che la clonazione finisse.
