## The system's permissions

permission-screen = Registrazione schermo e audio di sistema
permission-microphone = Microfono
permission-speech = Riconoscimento vocale
permission-full-disk = Accesso completo al disco
permission-local-network = Rete locale
permission-accessibility-why = Uso del computer: gli agenti fanno clic e scrivono in altre app.
permission-screen-why = Uso del computer e screenshot: gli agenti vedono le finestre in cui lavorano.
permission-microphone-why = Per dettare i prompt invece di scriverli.
permission-speech-why = Trasforma in testo ciò che detti e i video che guardano gli agenti.
permission-notifications-why = Una notifica quando un thread richiede il tuo intervento o finisce.
permission-full-disk-why = Gli agenti lavorano in Documenti, Scrivania o iCloud Drive senza una richiesta per ogni cartella.
permission-local-network-why = L’iPhone e gli altri computer raggiungono Trek su questo Wi-Fi. Viene chiesto quando ne abbini uno.
permission-replaced = Trek è stato sostituito su disco dopo l’avvio, quindi macOS ne sospende le autorizzazioni finché non lo riavvii.

## Asking for a feature's permissions

feature-computer-use = L’uso del computer richiede Accessibilità e Registrazione schermo
feature-dictation = La dettatura richiede Microfono e Riconoscimento vocale
feature-banners = Le notifiche richiedono l’autorizzazione Notifiche
feature-protected-folder = macOS ha negato all’agente l’accesso a { $folder }
feature-computer-use-why = Così l’agente può fare clic e scrivere in altre app e vedere le finestre in cui lavora.
feature-dictation-why = Così Trek può ascoltarti e trasformare in testo ciò che dici.
feature-banners-why = Così Trek può avvisarti quando un thread finisce mentre sei in un’altra app.
feature-protected-folder-why = Con Accesso completo al disco gli agenti lavorano in Documenti, Scrivania e iCloud Drive senza una richiesta per ogni cartella.
permission-allow = Consenti { $permission }
permission-open-settings = Apri impostazioni { $permission }

## Setup's checklist

setup-agents-ready = { $name } è pronto. Aggiungi altri agenti e i loro accessi.
setup-agents-none = Installa la CLI di un agente e accedi, oppure usa una chiave API o un modello locale.
setup-appearance = Tema, effetto vetro, animazioni e dimensione del testo.
setup-approvals = Quanto può fare un agente prima di chiederti conferma.
setup-api-keys = Modelli a consumo di token, da OpenRouter, Anthropic, OpenAI e altri.
setup-local-models = Ollama, LM Studio, llama.cpp o MLX su questo computer.
setup-phone = Segui e guida i thread dal telefono o da un altro computer.
setup-mac-permissions = Autorizzazioni del Mac
setup-mac-permissions-note = Facoltative: ognuna viene chiesta la prima volta che serve a una funzione.
setup-card = Completa la configurazione quando vuoi · { $done } di { $total } completati · prossimo passo: { $next }
setup-card-open = Configura

## The ways to start, with no agent ready

setup-have-claude = Ho un abbonamento Claude
setup-have-chatgpt = Ho un abbonamento ChatGPT
setup-start-free = Inizia gratis
setup-free-needs = Serve un account OpenRouter gratuito, da creare nel browser senza carta. I modelli gratuiti sono più lenti e hanno un limite giornaliero.
setup-not-signed-in = Installato, accesso non effettuato
setup-plan-used = Usa il tuo { $plan ->
    [claude] abbonamento Claude a pagamento tramite Claude Code
   *[chatgpt] abbonamento ChatGPT tramite Codex
}.
setup-plan-sign-in = { $plan ->
    [claude] Serve un abbonamento Claude a pagamento. Claude Code è installato: accedi con il tuo account.
   *[chatgpt] Serve un abbonamento ChatGPT. Codex è installato: accedi con il tuo account.
}
setup-plan-install = { $plan ->
    [claude] Serve un abbonamento Claude a pagamento. Trek installa Claude Code, poi accedi.
   *[chatgpt] Serve un abbonamento ChatGPT. Trek installa Codex, poi accedi.
}
setup-installing = Installazione di { $name } in corso…
setup-signing-in = Completa l’accesso a { $name } nel browser
setup-signing-in-note = Trek se ne accorge appena hai effettuato l’accesso.
setup-open-sign-in = Apri la pagina di accesso
setup-not-ready = { $name } non è ancora pronto
setup-use-key = Usa invece una chiave
setup-use-terminal = Fallo in un terminale
setup-other-ways = Altri modi
setup-how = Come vuoi iniziare?
setup-how-note = Trek funziona con l’AI che paghi già. Nessun abbonamento? Inizia gratis.
setup-way-key = Una chiave API
setup-way-local = Un modello su questo computer
setup-way-agent = Un altro agente

## Interactive artifacts: a page an agent wrote, live in a card

artifact-title = Artefatto interattivo
artifact-titled = Artefatto interattivo: { $title }
artifact-video-titled = Video: { $title }
artifact-writing = Artefatto interattivo in corso di scrittura
artifact-writing-titled = Artefatto interattivo in corso di scrittura: { $title }
artifact-building = Creazione in corso…
artifact-written = Interattivo · { $size } KB scritti, parte quando è completo
artifact-blank = Questa pagina è vuota.
artifact-cut = La risposta si è interrotta prima che questa pagina fosse completa.
artifact-too-big = Questa pagina è troppo grande per essere eseguita qui ({ $size } MB, Trek esegue pagine fino a { $most } MB).
artifact-copy-code = Copia codice
artifact-code-copied = Codice della pagina copiato
artifact-hide-code = Nascondi codice
artifact-show-code = Mostra codice
artifact-video-from = Video · da { $host }
artifact-video-from-web = Video · dal web
artifact-self-contained = Interattivo · senza contenuti esterni, in una sandbox
artifact-in-sandbox = Interattivo · in una sandbox
artifact-loads-from = Interattivo · carica da { $hosts }
artifact-local-refused = Trek non ha consentito { $hosts }: porta a questo computer o alla sua rete, che una pagina non può raggiungere.
artifact-ask = Questa pagina vuole caricare contenuti da { $hosts }.
artifact-ask-public = Questa pagina vuole caricare contenuti da { $hosts }. Chiunque può vedere quali file una pagina chiede a questo sito.
artifact-allow-always = Consenti sempre
artifact-open-link = Aprire { $host }?
artifact-video-held = Questo video è su { $host }. Si carica quando lo chiedi.
artifact-video-held-web = Questo video è sul web. Si carica quando lo chiedi.
artifact-load-video = Carica video
artifact-load-always = Sempre da questo sito
artifact-expand = Espandi
artifact-open-default = Apri nell’app predefinita
artifact-open-browser = Apri nel browser
artifact-copy-source = Copia codice sorgente
artifact-source-copied = Codice sorgente dell’artefatto copiato
artifact-run-again = Esegui di nuovo
artifact-hide-details = Nascondi dettagli
artifact-needs-webview = Gli artefatti interattivi richiedono il runtime WebView2 di Microsoft.
artifact-no-webview = Impossibile avviare una vista web: { $why }
artifact-no-dictation = Qui Trek non può usare la dettatura.
artifact-page = Pagina interattiva
artifact-send-secret = Questo thread aspetta un segreto. Inseriscilo nella sua scheda o rifiutala, poi invia di nuovo.
artifact-sent = Inviato da { $title }
artifact-send-archived = Il thread di questa scheda è archiviato, quindi la scheda non può inviare nulla.
artifact-send-nowhere = Questa scheda non è in un thread, quindi non ha dove inviare.

## How an interactive artifact's page is doing

artifact-no-container = Impossibile creare il contenitore della vista web.
artifact-still-loading = Caricamento ancora in corso…
artifact-nothing-yet = Questa pagina non mostra ancora nulla.
artifact-not-answering = Questa pagina non risponde ancora.
artifact-stopped = Questa pagina si è interrotta.
artifact-video-stopped = Questo video si è interrotto.
artifact-part-not-loaded = Una parte di questa pagina non si è caricata.
artifact-not-loaded = Questa pagina non è riuscita a caricare ciò che le serve.
artifact-part-not-run = Una parte di questa pagina non è stata eseguita.
artifact-not-run = Questa pagina ha avuto un problema prima di poter mostrare qualcosa.
artifact-load-failed = Non caricato: { $url }

## Dictation

dictation-microphone-refused = Per dettare, Trek ha bisogno dell’accesso al microfono.
dictation-speech-refused = Per dettare, Trek ha bisogno del riconoscimento vocale.
dictation-progress = { $done } di { $total } MB
dictation-model = Whisper base (multilingue)
dictation-unbundled = La dettatura funziona solo nell’app Trek completa.
dictation-no-recognizer = Il riconoscimento vocale non è disponibile su questo Mac.
dictation-no-setup = Impossibile preparare la registrazione.
dictation-no-start = Impossibile avviare la registrazione.
dictation-elsewhere = Per ora la dettatura è disponibile solo su macOS e Windows.
dictation-model-downloading = Il download del modello vocale è in corso. Riprova quando è finito.
dictation-model-not-deleted = Impossibile eliminare il modello vocale: { $error }

## Dictation on Windows, and why it couldn't start or stopped

dictation-online-off = La dettatura usa il riconoscimento vocale online di Windows, che è disattivato. Attivalo in Impostazioni › Privacy e sicurezza › Comandi vocali.
dictation-online-managed = La tua organizzazione ha disattivato il riconoscimento vocale online, che serve alla dettatura.
dictation-microphone-off = Windows non permette a Trek di usare il microfono. Attiva l’accesso al microfono per le app desktop in Impostazioni › Privacy e sicurezza › Microfono.
dictation-no-microphone = Non c’è nessun microfono. Collegane uno, oppure sceglilo in Impostazioni › Sistema › Audio.
dictation-microphone-busy = Un’altra app usa il microfono in esclusiva. Chiudila, poi riprova.
dictation-microphone-muted = Il microfono è disattivato in Windows. Riattivalo (con il suo tasto o in Impostazioni › Sistema › Audio › Input), poi riprova.
dictation-offline = Impossibile raggiungere il riconoscimento vocale online di Windows. Controlla la connessione a Internet, poi riprova.
dictation-language-unnamed = Windows non può dettare nella sua lingua di riconoscimento vocale. Scegline un’altra in Impostazioni › Data/ora e lingua › Riconoscimento vocale.
dictation-language = Windows non può dettare in questa lingua: { $language }. Scegli un’altra lingua di riconoscimento vocale in Impostazioni › Data/ora e lingua › Riconoscimento vocale.
dictation-unavailable = Il riconoscimento vocale di Windows non è disponibile su questo PC. Premi Win+H per dettare.
dictation-no-answer = Il riconoscimento vocale di Windows non ha risposto. Riprova tra un momento.
dictation-unclear = L’audio del microfono era troppo disturbato perché Windows lo capisse.
dictation-ended-unexplained = Il riconoscimento vocale di Windows si è interrotto senza dire perché.
dictation-code = Riconoscimento vocale di Windows non riuscito (errore { $code }).
dictation-model-offline = La dettatura funziona su questo PC, ma la prima volta scarica il suo modello vocale ({ $size }) e Trek non è riuscito a raggiungere Internet. Connettiti, poi riprova.
dictation-model-stopped = Il download del modello vocale si è interrotto ({ $why }). Riprova: riparte da dove si è fermato.
dictation-model-status = il server ha risposto { $status }
dictation-model-dropped = la connessione è caduta
dictation-model-not-saved = impossibile salvarlo: { $error }
dictation-model-not-yet = non è ancora stato scaricato
dictation-model-corrupt = Il modello vocale non è stato scaricato correttamente, quindi è stato eliminato. Riprova per scaricarlo da capo.
dictation-no-room = Su questo PC non c’è spazio per il modello vocale della dettatura ({ $size }). Libera un po’ di spazio, poi riprova.
dictation-model-unusable = Trek non è riuscito a caricare il suo modello vocale, quindi è stato eliminato. Riprova per scaricarlo da capo.
dictation-no-folder = La dettatura non ha una cartella in cui tenere il suo modello vocale.
dictation-not-transcribed = La dettatura non è riuscita a trasformare la registrazione in testo ({ $why }).
dictation-cant-run = Il processore di questo PC non può eseguire la dettatura di Trek, che richiede AVX2. Premi Win+H per dettare con la digitazione vocale di Windows.

## Trek Bots, the helper that reaches Contacts, Calendar, Reminders and Messages

helper-other-folder = Questo Trek non usa la sua solita cartella dei dati, quindi non può usare Contatti, Calendario, Promemoria o Messaggi.
helper-late = Trek Bots ha impiegato troppo a rispondere.
helper-stopped = Trek Bots si è interrotto prima di rispondere.
