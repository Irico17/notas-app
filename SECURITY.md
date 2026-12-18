# Política de seguridad / Security policy

## Versiones con soporte / Supported versions

Solo la última versión publicada recibe correcciones de seguridad.
Only the latest release receives security fixes.

## Cómo reportar / Reporting

No abras un issue público. Usa el reporte privado de GitHub:
<https://github.com/Irico17/notas-app/security/advisories/new>

Do not open a public issue. Use GitHub private vulnerability reporting (link above).
Incluye pasos de reproducción, versión y sistema operativo. Responderemos en un plazo
razonable (objetivo: 7 días) y coordinaremos la divulgación contigo.

## Alcance / Scope

Son relevantes, entre otros:

- Fuga de notas, audio o claves fuera de la máquina sin acción del usuario.
- Almacenamiento inseguro de la clave API de Anthropic (debe estar en el llavero del sistema).
- Servidor local de voz (`127.0.0.1`) usado por el plugin de Obsidian: autenticación por token,
  acceso desde otros orígenes o procesos.
- Descarga de modelos: verificación SHA-256, origen de la descarga.
- Escritura de archivos fuera de la bóveda o carpeta de notas (path traversal).
- Ejecución de la CLI de Claude Code con entrada controlada por terceros.

Fuera de alcance: vulnerabilidades en dependencias sin vía de explotación en Notas (repórtalas
al proyecto original) y ataques que requieren acceso físico o cuenta de usuario ya comprometida.
