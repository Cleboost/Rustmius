# Roadmap del fork de Rustmius

**Meta:** reemplazar Termius en PC, Mac y Android, sin cuenta obligatoria y sin secretos en texto plano.

`[x]` = hecho y con tests en verde. `[ ]` = pendiente, aunque el código ya exista (se indica).

## Para continuar en otra computadora

```bash
git clone -b desarrollo https://github.com/EduardoJGilA/Rustmius
cd Rustmius
cargo test --workspace
```

La rama `desarrollo` lo reúne todo. Las ramas por tema quedan por si se quiere proponer algo al
proyecto original por separado.

## Lo siguiente, en orden

- [ ] Correr `cargo test --workspace`. Los tests de la app de escritorio no se han corrido desde que se separó el core (Fase 6); solo compiló con `cargo check`.
- [ ] Correr `cargo clippy --workspace --all-targets -- -D warnings`, que el CI exige. Nunca se ha corrido.
- [ ] Abrir la app y revisar la interfaz nueva a mano. Nunca se ha visto en pantalla.
- [ ] Instalar en la MacBook con `./packages/macos/install.sh`.
- [ ] Importar los datos reales de Termius (`tools/termius/README.md`).
- [ ] Compilar la app Android (`android/README.md`).

## Fase 1: Cifrar secretos locales

- [x] Vault completo cifrado en `vault.enc` (AES-256-GCM), con la clave en el keyring del sistema
- [x] Master password si no hay keyring; nunca vuelve a texto plano en silencio
- [x] Migración que verifica antes de borrar el archivo plano
- [x] Contraseña de auto-unlock en el keyring
- [x] Probado contra un keyring real de Linux
- [ ] Probar con el llavero de macOS

## Fase 2: Linux ARM64

- [ ] Binario y `.deb` ARM64 en el workflow de release (escrito, nunca ejecutado en GitHub)

## Fase 3: Jump hosts

- [x] Host intermedio por host, `ProxyJump` de `~/.ssh/config` y `-J` en quick connect
- [x] Verificación de llave en cada salto y detección de ciclos

## Fase 4: Túneles

- [x] Local (`-L`), remoto (`-R`) y SOCKS5 (`-D`), en `127.0.0.1` por defecto
- [ ] Probar la pantalla a mano

## Fase 5: Uso diario

- [x] Snippets: insertar nunca ejecuta
- [x] Importar CSV
- [x] Traducción al español
- [x] Exportar de Termius (`tools/termius/export.py`), probado con una base ficticia cifrada
- [x] Importar en Rustmius: hosts, llaves, contraseñas, túneles, snippets y known hosts
- [ ] Probar con datos reales. El nombre de la tabla `snippets` de Termius es una suposición
- [ ] Borrar `termius.json` después de importar: contiene secretos en claro

## Fase 6: Core compartido

- [x] `crates/rustmius-core`: SSH, SFTP, túneles, terminal, vault y sync, sin `egui` (86 tests)
- [x] `crates/rustmius-mobile`: puente para Kotlin (5 tests)
- [ ] Tests de la app de escritorio tras la separación

## Fase 7: Android

Código escrito en `android/`, **sin compilar todavía**. Compilar la librería Rust para el teléfono
tampoco se terminó. Requiere Android 14 o posterior.

- [ ] Compilar la librería: `./android/build-rust.sh`
- [ ] Agregar el wrapper de Gradle (`gradle wrapper --gradle-version 9.6.1`) y compilar el APK
- [ ] Instalar en el Samsung S25 Ultra (USB o depuración inalámbrica)
- [ ] Probar: hosts, llaves, terminal y teclado, snippets, sesión en segundo plano, huella y sync
- [ ] SFTP
- [ ] Túneles
- [ ] Selección de texto en la terminal

## Fase 8: macOS

El código original ya soporta macOS y el release genera binarios para Apple Silicon e Intel.

- [ ] Probar `packages/macos/install.sh`, que compila y crea `Rustmius.app` (escrito, nunca ejecutado)
- [ ] Generar `Rustmius.app` en el workflow de release

## Sincronización

Usa un Gist secreto de GitHub. Los datos suben cifrados con la master password; el token solo da
acceso al Gist, no descifra nada.

- [x] Conservar los campos que esta versión no conozca, para no borrar datos de versiones futuras
- [ ] Usar un token de GitHub distinto por dispositivo, solo con permiso `gist`, para poder revocar uno
- [ ] Decidir: clave aleatoria de 256 bits compartida por QR, en vez de depender de la master password. Es más segura, pero rompe la compatibilidad con el Rustmius original

Ojo: el Rustmius original no conoce túneles ni snippets y puede quitarlos del Gist. Los equipos con
este fork los vuelven a subir en la siguiente sincronización.

## Fuera por ahora

- iOS, Docker, monitoreo e IA.
