/**
 * Translations. English text is the key: `t("Settings")` returns the text in the chosen
 * language, or the English text when there is no translation yet. The UI components
 * (SettingsCard, Expander, SubRow, SectionTitle, Toggle) translate their texts themselves.
 */

type Dict = Record<string, string>;

const de: Dict = {
  "Moving between PCs": "Zwischen PCs wechseln",
  "Working across PCs": "PC-übergreifend arbeiten",
  "Clipboard and files": "Zwischenablage und Dateien",
  "Sound and game controllers": "Ton und Controller",
  "Phone, scripts and automation": "Handy, Skripte und Automatisierung",
  "Find a setting": "Einstellung suchen",
  "Clear the search": "Suche löschen",
  "Both PCs": "Beide PCs",
  "Works across PCs: changing it here changes it on your connected PCs too.": "Wirkt PC-übergreifend: Eine Änderung hier gilt auch auf den verbundenen PCs.",
  "Keep these options the same on connected PCs": "Diese Optionen auf verbundenen PCs gleich halten",
  "Drag files to another PC": "Dateien auf einen anderen PC ziehen",
  "PCs on other networks": "PCs in anderen Netzwerken",
  "Test": "Testen",
  "Copy": "Kopieren",
  "Copied": "Kopiert",
  "Show": "Anzeigen",
  "Hide": "Ausblenden",
  "New token": "Neues Token",
  "Set up": "Einrichten",
  "Ready": "Bereit",
  "None": "Keiner",
  "Battery": "Akku",
  "charging": "lädt",
  "Not what you're looking for? Try another word, or clear the search.": "Nicht gefunden? Versuche ein anderes Wort oder lösche die Suche.",
  // Navigation and pages
  Home: "Start",
  Devices: "Geräte",
  "Screen layout": "Bildschirmanordnung",
  Diagnostics: "Diagnose",
  Settings: "Einstellungen",
  Pages: "Seiten",
  Main: "Hauptmenü",
  "Release control": "Steuerung freigeben",
  "Stay on this PC": "Auf diesem PC bleiben",
  "Staying on this PC": "Bleibt auf diesem PC",
  // Section titles
  About: "Info",
  Advanced: "Erweitert",
  "Arrangements and automation": "Anordnungen und Automatisierung",
  "Available on your network": "In deinem Netzwerk verfügbar",
  Clipboard: "Zwischenablage",
  "Finish setting up this PC": "Einrichtung dieses PCs abschließen",
  "Keyboard and mouse": "Tastatur und Maus",
  "Latency breakdown": "Aufschlüsselung der Verzögerung",
  Network: "Netzwerk",
  "Paired PCs": "Gekoppelte PCs",
  "Quick settings": "Schnelleinstellungen",
  "This PC": "Dieser PC",
  // Settings
  "A brief ring shows where the pointer is when it arrives on this PC from another one":
    "Ein kurzer Ring zeigt, wo der Zeiger ist, wenn er von einem anderen PC hierher kommt",
  "Absolute is precise for desktop work; relative suits games that read raw mouse input":
    "Absolut ist präzise für die Arbeit am Desktop; relativ passt zu Spielen, die rohe Mauseingaben lesen",
  "Add a PC": "PC hinzufügen",
  Address: "Adresse",
  "Advanced network settings": "Erweiterte Netzwerkeinstellungen",
  "Arrangements per network": "Anordnungen pro Netzwerk",
  "Battery and Wi-Fi": "Akku und WLAN",
  "Bigger copies are skipped (on either PC).": "Größere Kopien werden übersprungen (auf beiden PCs).",
  "Bold, links and tables copied from a browser or Word keep their look. Needs FlowKVM 0.7 on both PCs.":
    "Fett, Links und Tabellen aus einem Browser oder Word behalten ihr Aussehen. Benötigt FlowKVM 0.7 auf beiden PCs.",
  "Both keyboards and mice work both ways": "Beide Tastaturen und Mäuse funktionieren in beide Richtungen",
  "Brings the pointer back to this PC and releases every key, from anywhere":
    "Holt den Zeiger zu diesem PC zurück und lässt jede Taste los, von überall",
  "Check every few hours and download new versions in the background. You choose when to restart.":
    "Alle paar Stunden prüfen und neue Versionen im Hintergrund laden. Du entscheidest, wann neu gestartet wird.",
  "Closing the window leaves FlowKVM in the system tray, still sharing":
    "Beim Schließen bleibt FlowKVM im Infobereich und teilt weiter",
  "Command line": "Befehlszeile",
  "Compare with Settings → About on that PC to verify it": "Zum Prüfen mit Einstellungen → Info auf dem anderen PC vergleichen",
  "Connect manually": "Manuell verbinden",
  "Connected for": "Verbunden seit",
  "Connection port": "Verbindungsport",
  "Connection timeout": "Verbindungs-Timeout",
  "Copy on one PC and paste on the other: text, pictures and files. Sent over the encrypted connection.":
    "Auf einem PC kopieren, auf dem anderen einfügen: Text, Bilder und Dateien. Über die verschlüsselte Verbindung.",
  "Corner dead zone": "Tote Zone in den Ecken",
  "Corners stay on this PC, so Start and window buttons are easy to hit":
    "Ecken bleiben auf diesem PC, damit Start und Fensterknöpfe leicht zu treffen sind",
  "Ctrl and Cmd on a Mac": "Strg und Cmd auf einem Mac",
  "Diagnostics for a bug report": "Diagnose für einen Fehlerbericht",
  "Don't switch while a mouse button is held": "Nicht wechseln, solange eine Maustaste gedrückt ist",
  "Downloads and release notes": "Downloads und Versionshinweise",
  "Edge tolerance": "Kantentoleranz",
  "Estimated input delay": "Geschätzte Eingabeverzögerung",
  "Events per second": "Ereignisse pro Sekunde",
  "Fewer accidental switches. Each PC can have its own rule under Devices.":
    "Weniger versehentliche Wechsel. Jeder PC kann unter Geräte eine eigene Regel haben.",
  "Files and folders": "Dateien und Ordner",
  "Find PCs automatically": "PCs automatisch finden",
  "Fixed address of the other PC": "Feste Adresse des anderen PCs",
  "FlowKVM version": "FlowKVM-Version",
  "Games, videos and presentations keep the pointer on this PC":
    "Spiele, Videos und Präsentationen halten den Zeiger auf diesem PC",
  "Gap between screens that still counts as touching": "Abstand zwischen Bildschirmen, der noch als angrenzend gilt",
  "Heartbeat interval": "Heartbeat-Intervall",
  "Highlight the pointer": "Zeiger hervorheben",
  "How this PC appears on your other PCs": "So erscheint dieser PC auf deinen anderen PCs",
  "Keep awake together": "Gemeinsam wach bleiben",
  "Keep running when closed": "Beim Schließen weiterlaufen",
  "Keep text formatting": "Textformatierung behalten",
  "Key release safety": "Sicherheits-Tastenfreigabe",
  "Largest picture or set of files": "Größtes Bild oder größte Dateimenge",
  "Largest text": "Längster Text",
  "Local API": "Lokale API",
  "Lock together": "Gemeinsam sperren",
  "Locking this PC locks the connected PCs too, and the other way round":
    "Das Sperren dieses PCs sperrt auch die verbundenen PCs, und umgekehrt",
  "Log detail": "Protokolldetail",
  "Logs, settings (no keys) and connection statistics in one zip, saved in Downloads":
    "Protokolle, Einstellungen (ohne Schlüssel) und Verbindungsstatistiken in einer ZIP-Datei unter Downloads",
  "Median over recent heartbeats": "Median der letzten Heartbeats",
  "Minimum time between two switches": "Mindestzeit zwischen zwei Wechseln",
  Name: "Name",
  "Natural scrolling, like a touchpad": "Natürliches Scrollen, wie auf einem Touchpad",
  "Needed to control windows of apps that run as administrator":
    "Nötig, um Fenster von Apps zu steuern, die als Administrator laufen",
  "Network adapter": "Netzwerkadapter",
  "Network round trip": "Netzwerk-Umlaufzeit",
  Off: "Aus",
  "Open on the phone": "Auf dem Telefon öffnen",
  "Optional. Connect to this address instead of discovering it.":
    "Optional. Mit dieser Adresse verbinden, statt sie zu suchen.",
  "Other PCs show this for this PC under Devices": "Andere PCs zeigen dies für diesen PC unter Geräte",
  Paired: "Gekoppelt",
  "Phone remote": "Telefon als Fernbedienung",
  Pictures: "Bilder",
  "Pointer movement": "Zeigerbewegung",
  "Pointer speed on this PC": "Zeigergeschwindigkeit auf diesem PC",
  "Ports, discovery and timeouts. Changing these restarts networking.":
    "Ports, Suche und Timeouts. Änderungen starten das Netzwerk neu.",
  "Reach screens across gaps": "Bildschirme über Lücken hinweg erreichen",
  "Received files": "Empfangene Dateien",
  "Reconnect automatically": "Automatisch neu verbinden",
  "Reconnect paired PCs after sleep, network changes or restarts":
    "Gekoppelte PCs nach Ruhezustand, Netzwerkwechsel oder Neustart wieder verbinden",
  "Release shortcut": "Freigabe-Tastenkürzel",
  Requests: "Anfragen",
  "Reverse scrolling": "Umgekehrtes Scrollen",
  "Run commands": "Befehle ausführen",
  "Run a command when the pointer moves to another PC, a PC connects or disconnects, or this PC is locked":
    "Einen Befehl ausführen, wenn der Zeiger zu einem anderen PC wechselt, ein PC sich verbindet oder trennt oder dieser PC gesperrt wird",
  "Running as administrator": "Als Administrator ausgeführt",
  "Save the current arrangement for this network": "Aktuelle Anordnung für dieses Netzwerk speichern",
  "Screen edge switching": "Wechsel an Bildschirmkanten",
  "Screenshots and copied images. Needs FlowKVM 0.3 or later on both PCs.":
    "Screenshots und kopierte Bilder. Benötigt FlowKVM 0.3 oder neuer auf beiden PCs.",
  "Scroll speed on this PC": "Scrollgeschwindigkeit auf diesem PC",
  "Security fingerprint": "Sicherheits-Fingerabdruck",
  "Settings and logs": "Einstellungen und Protokolle",
  "Share game controllers": "Gamecontroller teilen",
  "Shared clipboard": "Gemeinsame Zwischenablage",
  Shortcut: "Tastenkürzel",
  "Silence before a connection counts as lost": "Stille, bevor eine Verbindung als verloren gilt",
  "Silence before a controlled PC releases every held key": "Stille, bevor ein gesteuerter PC alle gedrückten Tasten loslässt",
  "Some settings are managed by your organization": "Einige Einstellungen werden von deiner Organisation verwaltet",
  "Sound follows the pointer": "Ton folgt dem Zeiger",
  "Stops drags and window moves from crossing over by accident":
    "Verhindert, dass Ziehen und Fensterverschieben versehentlich hinüberwechseln",
  "Swap them so shortcuts use the same fingers: Ctrl+C here is Cmd+C on the Mac":
    "Tauschen, damit Kürzel dieselben Finger nutzen: Strg+C hier ist Cmd+C auf dem Mac",
  "Switch PCs with the keyboard": "PCs mit der Tastatur wechseln",
  "Switch arrangement by network": "Anordnung je nach Netzwerk wechseln",
  "Switch cooldown": "Wechselpause",
  "TCP. Must match on both PCs.": "TCP. Muss auf beiden PCs gleich sein.",
  "The phone asks for it once": "Das Telefon fragt einmal danach",
  "To cross onto this PC": "Um auf diesen PC zu wechseln",
  "To cross to another PC": "Um zu einem anderen PC zu wechseln",
  "Turn it on to see the address and PIN": "Einschalten, um Adresse und PIN zu sehen",
  "Turns it on and off from anywhere. Leave empty for none.": "Schaltet es von überall ein und aus. Leer lassen für keines.",
  Type: "Typ",
  "Update automatically": "Automatisch aktualisieren",
  "Use whichever keyboard and mouse you touch": "Die Tastatur und Maus nutzen, die du berührst",
  "When PCs can't find each other automatically (VPNs, guest or segmented networks)":
    "Wenn sich PCs nicht automatisch finden (VPNs, Gast- oder getrennte Netzwerke)",
  "When the pointer crosses to another PC": "Wenn der Zeiger zu einem anderen PC wechselt",
  "Where FlowKVM listens and announces this PC": "Wo FlowKVM lauscht und diesen PC ankündigt",
  "While a full-screen app is in front": "Solange eine Vollbild-App vorne ist",
  "While connected, pauses Wi-Fi power saving and background scans that cause lag spikes. Uses a little more battery.":
    "Pausiert während der Verbindung WLAN-Energiesparen und Hintergrundsuchen, die Ruckler verursachen. Braucht etwas mehr Akku.",
  "While you use any of your PCs, the connected ones don't go to sleep or turn their screens off":
    "Solange du einen deiner PCs nutzt, gehen die verbundenen nicht in den Ruhezustand und lassen den Bildschirm an",
  "Wi-Fi low latency": "WLAN mit geringer Latenz",
  "Wi-Fi signal": "WLAN-Signal",
  "Language": "Sprache",
  "The app's language": "Sprache der App",
  "Same as the system": "Wie das System",
};

const es: Dict = {
  "Moving between PCs": "Moverse entre PCs",
  "Working across PCs": "Trabajar entre PCs",
  "Clipboard and files": "Portapapeles y archivos",
  "Sound and game controllers": "Sonido y mandos",
  "Phone, scripts and automation": "Teléfono, scripts y automatización",
  "Find a setting": "Buscar un ajuste",
  "Clear the search": "Borrar la búsqueda",
  "Both PCs": "Ambos PCs",
  "Works across PCs: changing it here changes it on your connected PCs too.": "Funciona entre PCs: al cambiarlo aquí también cambia en los PCs conectados.",
  "Keep these options the same on connected PCs": "Mantener estas opciones iguales en los PCs conectados",
  "Drag files to another PC": "Arrastrar archivos a otro PC",
  "PCs on other networks": "PCs en otras redes",
  "Test": "Probar",
  "Copy": "Copiar",
  "Copied": "Copiado",
  "Show": "Mostrar",
  "Hide": "Ocultar",
  "New token": "Nuevo token",
  "Set up": "Configurar",
  "Ready": "Listo",
  "None": "Ninguno",
  "Battery": "Batería",
  "charging": "cargando",
  "Not what you're looking for? Try another word, or clear the search.": "¿No lo encuentras? Prueba otra palabra o borra la búsqueda.",
  Home: "Inicio",
  Devices: "Dispositivos",
  "Screen layout": "Disposición de pantallas",
  Diagnostics: "Diagnóstico",
  Settings: "Configuración",
  Pages: "Páginas",
  Main: "Principal",
  "Release control": "Liberar el control",
  "Stay on this PC": "Quedarse en este PC",
  "Staying on this PC": "Quedándose en este PC",
  About: "Acerca de",
  Advanced: "Avanzado",
  "Arrangements and automation": "Disposiciones y automatización",
  "Available on your network": "Disponibles en tu red",
  Clipboard: "Portapapeles",
  "Finish setting up this PC": "Termina de configurar este PC",
  "Keyboard and mouse": "Teclado y ratón",
  "Latency breakdown": "Desglose del retardo",
  Network: "Red",
  "Paired PCs": "PC emparejados",
  "Quick settings": "Ajustes rápidos",
  "This PC": "Este PC",
  "A brief ring shows where the pointer is when it arrives on this PC from another one":
    "Un breve anillo muestra dónde está el puntero cuando llega a este PC desde otro",
  "Absolute is precise for desktop work; relative suits games that read raw mouse input":
    "Absoluto es preciso para el escritorio; relativo va mejor con juegos que leen el ratón en bruto",
  "Add a PC": "Añadir un PC",
  Address: "Dirección",
  "Advanced network settings": "Configuración de red avanzada",
  "Arrangements per network": "Disposiciones por red",
  "Battery and Wi-Fi": "Batería y Wi-Fi",
  "Bigger copies are skipped (on either PC).": "Las copias más grandes se omiten (en cualquiera de los PC).",
  "Bold, links and tables copied from a browser or Word keep their look. Needs FlowKVM 0.7 on both PCs.":
    "La negrita, los enlaces y las tablas copiados de un navegador o de Word conservan su aspecto. Requiere FlowKVM 0.7 en ambos PC.",
  "Both keyboards and mice work both ways": "Ambos teclados y ratones funcionan en los dos sentidos",
  "Brings the pointer back to this PC and releases every key, from anywhere":
    "Devuelve el puntero a este PC y suelta todas las teclas, desde cualquier lugar",
  "Check every few hours and download new versions in the background. You choose when to restart.":
    "Comprueba cada pocas horas y descarga las nuevas versiones en segundo plano. Tú eliges cuándo reiniciar.",
  "Closing the window leaves FlowKVM in the system tray, still sharing":
    "Al cerrar la ventana, FlowKVM sigue en la bandeja del sistema compartiendo",
  "Command line": "Línea de comandos",
  "Compare with Settings → About on that PC to verify it": "Compáralo con Configuración → Acerca de en ese PC para verificarlo",
  "Connect manually": "Conectar manualmente",
  "Connected for": "Conectado desde hace",
  "Connection port": "Puerto de conexión",
  "Connection timeout": "Tiempo de espera de conexión",
  "Copy on one PC and paste on the other: text, pictures and files. Sent over the encrypted connection.":
    "Copia en un PC y pega en el otro: texto, imágenes y archivos. Se envía por la conexión cifrada.",
  "Corner dead zone": "Zona muerta en las esquinas",
  "Corners stay on this PC, so Start and window buttons are easy to hit":
    "Las esquinas se quedan en este PC, así Inicio y los botones de ventana son fáciles de alcanzar",
  "Ctrl and Cmd on a Mac": "Ctrl y Cmd en un Mac",
  "Diagnostics for a bug report": "Diagnóstico para un informe de error",
  "Don't switch while a mouse button is held": "No cambiar mientras se mantiene pulsado un botón del ratón",
  "Downloads and release notes": "Descargas y notas de la versión",
  "Edge tolerance": "Tolerancia de bordes",
  "Estimated input delay": "Retardo de entrada estimado",
  "Events per second": "Eventos por segundo",
  "Fewer accidental switches. Each PC can have its own rule under Devices.":
    "Menos cambios accidentales. Cada PC puede tener su propia regla en Dispositivos.",
  "Files and folders": "Archivos y carpetas",
  "Find PCs automatically": "Encontrar PC automáticamente",
  "Fixed address of the other PC": "Dirección fija del otro PC",
  "FlowKVM version": "Versión de FlowKVM",
  "Games, videos and presentations keep the pointer on this PC":
    "Los juegos, vídeos y presentaciones mantienen el puntero en este PC",
  "Gap between screens that still counts as touching": "Separación entre pantallas que aún cuenta como contigua",
  "Heartbeat interval": "Intervalo de latido",
  "Highlight the pointer": "Resaltar el puntero",
  "How this PC appears on your other PCs": "Cómo aparece este PC en tus otros PC",
  "Keep awake together": "Mantener despiertos juntos",
  "Keep running when closed": "Seguir funcionando al cerrar",
  "Keep text formatting": "Conservar el formato del texto",
  "Key release safety": "Liberación de teclas de seguridad",
  "Largest picture or set of files": "Imagen o conjunto de archivos más grande",
  "Largest text": "Texto más largo",
  "Local API": "API local",
  "Lock together": "Bloquear juntos",
  "Locking this PC locks the connected PCs too, and the other way round":
    "Bloquear este PC bloquea también los PC conectados, y al revés",
  "Log detail": "Detalle del registro",
  "Logs, settings (no keys) and connection statistics in one zip, saved in Downloads":
    "Registros, configuración (sin claves) y estadísticas de conexión en un zip, guardado en Descargas",
  "Median over recent heartbeats": "Mediana de los últimos latidos",
  "Minimum time between two switches": "Tiempo mínimo entre dos cambios",
  Name: "Nombre",
  "Natural scrolling, like a touchpad": "Desplazamiento natural, como en un panel táctil",
  "Needed to control windows of apps that run as administrator":
    "Necesario para controlar ventanas de apps que se ejecutan como administrador",
  "Network adapter": "Adaptador de red",
  "Network round trip": "Ida y vuelta por la red",
  Off: "Desactivado",
  "Open on the phone": "Abrir en el teléfono",
  "Optional. Connect to this address instead of discovering it.":
    "Opcional. Conectar a esta dirección en lugar de buscarla.",
  "Other PCs show this for this PC under Devices": "Los otros PC muestran esto para este PC en Dispositivos",
  Paired: "Emparejado",
  "Phone remote": "Teléfono como mando",
  Pictures: "Imágenes",
  "Pointer movement": "Movimiento del puntero",
  "Pointer speed on this PC": "Velocidad del puntero en este PC",
  "Ports, discovery and timeouts. Changing these restarts networking.":
    "Puertos, búsqueda y tiempos de espera. Cambiarlos reinicia la red.",
  "Reach screens across gaps": "Alcanzar pantallas separadas",
  "Received files": "Archivos recibidos",
  "Reconnect automatically": "Reconectar automáticamente",
  "Reconnect paired PCs after sleep, network changes or restarts":
    "Reconectar los PC emparejados tras suspender, cambiar de red o reiniciar",
  "Release shortcut": "Atajo de liberación",
  Requests: "Solicitudes",
  "Reverse scrolling": "Desplazamiento invertido",
  "Run commands": "Ejecutar comandos",
  "Run a command when the pointer moves to another PC, a PC connects or disconnects, or this PC is locked":
    "Ejecutar un comando cuando el puntero pasa a otro PC, un PC se conecta o desconecta, o este PC se bloquea",
  "Running as administrator": "Ejecutándose como administrador",
  "Save the current arrangement for this network": "Guardar la disposición actual para esta red",
  "Screen edge switching": "Cambio por los bordes de pantalla",
  "Screenshots and copied images. Needs FlowKVM 0.3 or later on both PCs.":
    "Capturas e imágenes copiadas. Requiere FlowKVM 0.3 o posterior en ambos PC.",
  "Scroll speed on this PC": "Velocidad de desplazamiento en este PC",
  "Security fingerprint": "Huella de seguridad",
  "Settings and logs": "Configuración y registros",
  "Share game controllers": "Compartir mandos de juego",
  "Shared clipboard": "Portapapeles compartido",
  Shortcut: "Atajo",
  "Silence before a connection counts as lost": "Silencio antes de dar por perdida una conexión",
  "Silence before a controlled PC releases every held key": "Silencio antes de que un PC controlado suelte todas las teclas",
  "Some settings are managed by your organization": "Tu organización administra algunas opciones",
  "Sound follows the pointer": "El sonido sigue al puntero",
  "Stops drags and window moves from crossing over by accident":
    "Evita que arrastrar o mover ventanas pase al otro PC por accidente",
  "Swap them so shortcuts use the same fingers: Ctrl+C here is Cmd+C on the Mac":
    "Intercámbialos para usar los mismos dedos: Ctrl+C aquí es Cmd+C en el Mac",
  "Switch PCs with the keyboard": "Cambiar de PC con el teclado",
  "Switch arrangement by network": "Cambiar la disposición según la red",
  "Switch cooldown": "Pausa entre cambios",
  "TCP. Must match on both PCs.": "TCP. Debe coincidir en ambos PC.",
  "The phone asks for it once": "El teléfono lo pide una vez",
  "To cross onto this PC": "Para pasar a este PC",
  "To cross to another PC": "Para pasar a otro PC",
  "Turn it on to see the address and PIN": "Actívalo para ver la dirección y el PIN",
  "Turns it on and off from anywhere. Leave empty for none.": "Lo activa y desactiva desde cualquier lugar. Déjalo vacío para ninguno.",
  Type: "Tipo",
  "Update automatically": "Actualizar automáticamente",
  "Use whichever keyboard and mouse you touch": "Usar el teclado y el ratón que toques",
  "When PCs can't find each other automatically (VPNs, guest or segmented networks)":
    "Cuando los PC no se encuentran solos (VPN, redes de invitados o segmentadas)",
  "When the pointer crosses to another PC": "Cuando el puntero pasa a otro PC",
  "Where FlowKVM listens and announces this PC": "Dónde escucha FlowKVM y anuncia este PC",
  "While a full-screen app is in front": "Mientras haya una app a pantalla completa delante",
  "While connected, pauses Wi-Fi power saving and background scans that cause lag spikes. Uses a little more battery.":
    "Mientras está conectado, pausa el ahorro de energía del Wi-Fi y las búsquedas en segundo plano que causan tirones. Gasta algo más de batería.",
  "While you use any of your PCs, the connected ones don't go to sleep or turn their screens off":
    "Mientras usas cualquiera de tus PC, los conectados no se suspenden ni apagan la pantalla",
  "Wi-Fi low latency": "Wi-Fi de baja latencia",
  "Wi-Fi signal": "Señal Wi-Fi",
  Language: "Idioma",
  "The app's language": "Idioma de la aplicación",
  "Same as the system": "Igual que el sistema",
};

export const LANGUAGES: { value: string; label: string }[] = [
  { value: "", label: "Same as the system" },
  { value: "en", label: "English" },
  { value: "de", label: "Deutsch" },
  { value: "es", label: "Español" },
];

const DICTS: Record<string, Dict> = { de, es };

let current: Dict | null = null;

/** Use `lang` ("" = the system language). */
export function setLanguage(lang: string) {
  const code = (lang || navigator.language || "en").slice(0, 2).toLowerCase();
  current = DICTS[code] ?? null;
  document.documentElement.lang = DICTS[code] ? code : "en";
}

/** `text` in the chosen language (English when there is no translation). */
export function t(text: string): string {
  return current?.[text] ?? text;
}

/** Translate a React node when it is plain text. */
export function tn<T>(node: T): T {
  return (typeof node === "string" ? t(node) : node) as T;
}

setLanguage("");
