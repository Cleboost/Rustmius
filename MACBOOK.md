# Seguir en la MacBook

Pasos en orden. Los comandos se corren en la Terminal; desde el paso 3, dentro de la carpeta `Rustmius`.
El estado completo del proyecto está en [ROADMAP-FORK.md](ROADMAP-FORK.md).

## 1. Preparar la Mac

```bash
xcode-select --install
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Cierra y abre la Terminal al terminar.

## 2. Descargar el proyecto

```bash
git clone -b desarrollo https://github.com/EduardoJGilA/Rustmius.git
cd Rustmius
```

Si ya estaba clonado: `git fetch && git switch desarrollo && git pull`.

## 3. Probar e instalar la app de Mac

```bash
cargo test --workspace --locked
cargo run
./packages/macos/install.sh
```

El último comando compila la app y la pone en `/Applications`; si ya hay un `Rustmius.app` ahí, lo
reemplaza. **Nunca se ha ejecutado en una Mac**, así que puede necesitar arreglos.

Revisar:

- [ ] La app abre desde Aplicaciones y muestra su icono.
- [ ] La bóveda se guarda en el llavero de macOS y sigue ahí al reabrir. Si macOS pide permiso, elige **Permitir siempre**.
- [ ] Funcionan la terminal, los archivos (SFTP) y un túnel con un servidor real.
- [ ] Se ven bien el tema claro, el oscuro y los temas de la terminal.

## 4. Traer los datos de Termius

Sigue [tools/termius/README.md](tools/termius/README.md) en la computadora donde Termius tenga la sesión
iniciada. El archivo `termius.json` queda **sin cifrar**: no lo subas a Git y bórralo después de importar.

- [ ] Hosts, llaves y snippets importados.
- [ ] `termius.json` borrado.

## 5. Sincronizar los dispositivos

Crea en GitHub un token clásico **por dispositivo**, solo con el permiso `gist`. Usa la misma contraseña
maestra en todos. No guardes los tokens en el proyecto.

- [ ] Un cambio hecho en la Mac aparece en la PC.
- [ ] Un cambio hecho en la Mac aparece en Android, incluidos los snippets.

## 6. Android desde la Mac (opcional)

Necesita JDK 17 y [Android Studio](https://developer.android.com/studio). En su SDK Manager instala la
plataforma 37.1 y el NDK 30.0.16248370.

```bash
rustup target add aarch64-linux-android
export ANDROID_HOME=~/Library/Android/sdk
export JAVA_HOME=$(/usr/libexec/java_home -v 17)
./android/build-rust.sh
(cd android && ./gradlew :app:assembleDebug)
```

Conecta el teléfono. Por Wi-Fi hay que emparejarlo también con la Mac: Opciones de desarrollador →
Depuración inalámbrica → Vincular dispositivo con código de vinculación.

```bash
"$ANDROID_HOME/platform-tools/adb" pair IP:PUERTO
"$ANDROID_HOME/platform-tools/adb" install -r android/app/build/outputs/apk/debug/app-debug.apk
```

Si sale `INSTALL_FAILED_UPDATE_INCOMPATIBLE`, la app instalada se compiló en otra computadora.
Desinstálala del teléfono y repite; **eso borra los datos que tenga la app**.

- [ ] En el S25 Ultra: terminal, archivos, túneles y sesión en segundo plano.
- [ ] Crear la llave de firma del APK, guardarla fuera del repositorio y con respaldo.

La versión de depuración es solo para pruebas; para servidores reales usa la firmada.

## 7. Skills de Claude Code (opcional)

Las skills se instalan en cada computadora. La de diseño para Android:

```bash
npx skills add https://github.com/ehmo/platform-design-skills --skill android-design-guidelines
```

Otros repositorios usados: [android/skills](https://github.com/android/skills),
[rcosteira79/android-skills](https://github.com/rcosteira79/android-skills),
[claude-android-ninja](https://github.com/Drjacky/claude-android-ninja),
[mobile-app-ui-design](https://github.com/ceorkm/mobile-app-ui-design) y
[claude-android-skill](https://github.com/dpconde/claude-android-skill).

## 8. Guardar los avances

Marca lo terminado en `ROADMAP-FORK.md` y luego:

```bash
git status
git add ARCHIVOS
git commit -m "Describe el cambio"
git push origin desarrollo
```

No crees un tag `v*` hasta querer publicar: eso inicia un release en GitHub.
