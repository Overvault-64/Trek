# Trek for Android

A native Android app (Kotlin, Jetpack Compose) for Trek: pair with Trek on a computer, see what needs
you, answer it, and keep threads going while the agents run on the computer. It speaks the same
protocol as Trek on iPhone (docs/MOBILE.md) and trusts the computer the same way: TLS pinned to the
certificate fingerprint in the pairing code.

Debug builds only for now.

## Build and run

Needs JDK 17 or later and the Android SDK (platform 35, build tools 35).

```sh
cd android
echo "sdk.dir=$ANDROID_HOME" > local.properties   # once, if ANDROID_HOME isn't set for Gradle
./gradlew testDebugUnitTest                         # unit tests
./gradlew assembleDebug                             # app/build/outputs/apk/debug/app-debug.apk
```

On a shared Mac, run Gradle under the build lock: `lockf -k /tmp/trek-cargo.lock ./gradlew …`.

Install the APK on an emulator or a phone (`adb install -r app/build/outputs/apk/debug/app-debug.apk`).
The debug app's id is `dev.trek.mobile.debug`.

## Pairing

On the computer: Trek › Settings › Phone & Machines › Show pairing code › Trek on iPhone. The same
`trek://pair` code pairs this app. Scan it with Scan the code inside Trek, not with the phone's camera
app (another app could answer a `trek://` link), or type the address, the code and the short
fingerprint. Nothing is sent until you confirm the fingerprint.

To try it without your own Trek, run the isolated Trek of the verify-trek skill and start its phone
server (`.agents/skills/verify-trek/references/features/phone-companion.md`). From the Android
emulator, the computer is also reachable at `10.0.2.2`.

## Layout

| Folder | What |
|---|---|
| `net/` | Fingerprints and pins, the pairing link, the pinned TLS client, the connection (dial every address, `pair`/`hello`, heartbeat) |
| `proto/` | Protocol v1 messages, read leniently: unknown fields and types are ignored, a list element that doesn't decode is left out |
| `store/` | Pairings and the device id, sealed with an Android Keystore key, left out of backups |
| `model/` | The app's state: every paired computer's threads, merged |
| `ui/` | Compose screens and Trek's colours (docs/COLOUR.md) |

## Security

As on the iPhone (docs/MOBILE.md, "TLS and pinning"):

- The connection is `wss://`, and the SHA-256 of the computer's certificate is the whole trust
  decision. No CA, no host-name check. `pair` and `hello` are sent only once the pin was checked.
- A computer that answers with another certificate is never trusted silently: the app stops and says
  "This computer's identity changed".
- Plain `ws://` only after the "Unencrypted connection" warning, chosen by the user.
- The token is stored sealed with an Android Keystore key, never backed up or moved to another phone.
