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

- [x] Correr `cargo test --workspace` (154 tests en verde en Windows).
- [x] Correr `cargo clippy --workspace --all-targets -- -D warnings`, que el CI exige (limpio en Windows, Linux ARM64 y macOS).
- [x] Abrir la app y revisar la interfaz nueva a mano.
- [x] Instalar en la MacBook y probarla a mano: pasos en [MACBOOK.md](MACBOOK.md).
- [ ] Importar los datos reales de Termius (`tools/termius/README.md`).
- [x] Compilar la app Android (`android/README.md`).
- [ ] Instalar el APK en el Samsung S25 Ultra y probarlo con servidores reales.

## Fase 1: Cifrar secretos locales

- [x] Vault completo cifrado en `vault.enc` (AES-256-GCM), con la clave en el keyring del sistema
- [x] Master password si no hay keyring; nunca vuelve a texto plano en silencio
- [x] Migración que verifica antes de borrar el archivo plano
- [x] Contraseña de auto-unlock en el keyring
- [x] Probado contra un keyring real de Linux
- [ ] Probar con el llavero de macOS

## Fase 2: Linux ARM64

- [x] Compilar el binario y el `.deb` ARM64 en una Raspberry Pi
- [ ] Binario y `.deb` ARM64 en el workflow de release (escrito, nunca ejecutado en GitHub)

## Fase 3: Jump hosts

- [x] Host intermedio por host, `ProxyJump` de `~/.ssh/config` y `-J` en quick connect
- [x] Verificación de llave en cada salto y detección de ciclos

## Fase 4: Túneles

- [x] Local (`-L`), remoto (`-R`) y SOCKS5 (`-D`), en `127.0.0.1` por defecto
- [x] Probar la pantalla: crear, iniciar, detener y editar un túnel local contra un servidor SSH desechable (los otros dos tipos, con un test)

## Fase 5: Uso diario

- [x] Snippets: insertar nunca ejecuta
- [x] Importar CSV
- [x] Traducción al español
- [x] Buscador de hosts, atajos de teclado y botón Reconectar en el escritorio
- [x] Editar un host conserva su grupo
- [x] Grupos de hosts en la pantalla, también en Android y al importar de Termius o CSV
- [x] Buscar texto en la terminal, en el escritorio y en Android
- [x] Dividir la pantalla del escritorio en dos sesiones
- [x] Seleccionar con el ratón dentro de programas que lo capturan (Claude Code, tmux, vim), o con Mayús+arrastrar
- [x] Tema claro, oscuro o del sistema, y 24 temas de terminal (Dracula, Tokyo Night, Nord...)
- [x] Exportar de Termius (`tools/termius/export.py`), probado con una base ficticia cifrada
- [x] Importar en Rustmius: hosts, llaves, contraseñas, túneles, snippets y known hosts
- [ ] Probar con datos reales. El nombre de la tabla `snippets` de Termius es una suposición
- [ ] Borrar `termius.json` después de importar: contiene secretos en claro

## Fase 6: Core compartido

- [x] `crates/rustmius-core`: SSH, SFTP, túneles, terminal, vault y sync, sin `egui` (94 tests)
- [x] `crates/rustmius-mobile`: puente para Kotlin (10 tests, más uno contra un servidor SSH desechable)
- [x] Tests de la app de escritorio tras la separación

## Fase 7: Android

Requiere Android 14 o posterior. Compilada en Windows y probada en un emulador de Android 16 (x86-64)
contra un servidor SSH local desechable. En el Galaxy S25 Ultra (Android 17) se instala y abre; falta probar conexiones.

- [x] Compilar la librería: `./android/build-rust.sh` (arm64 y, para el emulador, `ABI=x86_64`)
- [x] Rediseño: tema claro/oscuro, Material You opcional, 24 temas de terminal, logos por sistema, miniaturas de sesiones, barra lateral en horizontal y botón Reconectar
- [x] Agregar el wrapper de Gradle 9.6.1 y compilar el APK
- [x] SFTP: navegar, subir, descargar, renombrar, crear carpetas y borrar
- [x] Túneles locales, remotos y SOCKS5
- [x] Selección de texto en la terminal: mantener presionado, arrastrar y copiar
- [x] Probar en el emulador: hosts, llaves, terminal y teclado, sesión en segundo plano, huella y español
- [x] Desplazar en tmux, vim y similares, con inercia y botón para ir al final
- [x] Mantener presionado y deslizar para enviar flechas, y repetir las flechas de la barra
- [x] Importar el archivo de Termius o CSV desde Ajustes
- [x] Probar esos gestos en el emulador: historial, `less`, modo ratón y flechas
- [x] Probar en el emulador: importar, túneles remoto y SOCKS5 y cancelar una descarga
- [ ] Probar esos gestos y la importación en un teléfono
- [ ] Probar snippets y sync (necesitan un token de GitHub)
- [ ] Repetir las pruebas en el Samsung S25 Ultra (la app ya está instalada ahí)
- [x] Firmar el APK de release, con la llave fuera del repositorio (`android/README.md`)
- [x] Cambiar el APK de depuración del teléfono por el firmado
- [ ] Guardar una copia de la llave de firma en otro lugar

## Fase 8: macOS

El código original ya soporta macOS y el release genera binarios para Apple Silicon e Intel.

- [x] Probar `packages/macos/install.sh`, que compila y crea `Rustmius.app` (macOS 27, Apple Silicon)
- [ ] Generar `Rustmius.app` en el workflow de release (escrito, nunca ejecutado en GitHub)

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
