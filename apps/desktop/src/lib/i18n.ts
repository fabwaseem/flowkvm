/**
 * Translations. English text is the key: `t("Settings")` returns the text in the chosen
 * language, or the English text when there is no translation yet. The UI components
 * (SettingsCard, Expander, SubRow, SectionTitle, Toggle) translate their texts themselves.
 */

import it from "./locales/it";
import ja from "./locales/ja";
import nl from "./locales/nl";
import pl from "./locales/pl";
import zh from "./locales/zh";

type Dict = Record<string, string>;

const de: Dict = {
  "Moving between PCs": "Zwischen PCs wechseln",
  "Working across PCs": "PC-übergreifend arbeiten",
  "Clipboard and files": "Zwischenablage und Dateien",
  "Sound and game controllers": "Ton und Controller",
  "Phone, scripts and automation": "Handy, Skripte und Automatisierung",
  "Find a setting": "Einstellung suchen",
  "Clear the search": "Suche löschen",
  "All PCs": "Alle PCs",
  "Set on the PC that shares its keyboard and mouse; the PCs it controls follow it.":
    "Wird auf dem PC eingestellt, der Tastatur und Maus teilt; die gesteuerten PCs übernehmen es.",
  "Drag files to another PC": "Dateien auf einen anderen PC ziehen",
  "PCs on other networks": "PCs in anderen Netzwerken",
  Test: "Testen",
  Copy: "Kopieren",
  Copied: "Kopiert",
  Show: "Anzeigen",
  Hide: "Ausblenden",
  "New token": "Neues Token",
  "Set up": "Einrichten",
  Ready: "Bereit",
  None: "Keiner",
  Battery: "Akku",
  charging: "lädt",
  "Not what you're looking for? Try another word, or clear the search.":
    "Nicht gefunden? Versuche ein anderes Wort oder lösche die Suche.",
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
  "Bigger copies are skipped (on either PC).":
    "Größere Kopien werden übersprungen (auf beiden PCs).",
  "Bold, links and tables copied from a browser or Word keep their look. Needs FlowKVM 0.7 on both PCs.":
    "Fett, Links und Tabellen aus einem Browser oder Word behalten ihr Aussehen. Benötigt FlowKVM 0.7 auf beiden PCs.",
  "Both keyboards and mice work both ways":
    "Beide Tastaturen und Mäuse funktionieren in beide Richtungen",
  "Brings the pointer back to this PC and releases every key, from anywhere":
    "Holt den Zeiger zu diesem PC zurück und lässt jede Taste los, von überall",
  "Check every few hours and download new versions in the background. You choose when to restart.":
    "Alle paar Stunden prüfen und neue Versionen im Hintergrund laden. Du entscheidest, wann neu gestartet wird.",
  "Closing the window leaves FlowKVM in the system tray, still sharing":
    "Beim Schließen bleibt FlowKVM im Infobereich und teilt weiter",
  "Command line": "Befehlszeile",
  "Compare with Settings → About on that PC to verify it":
    "Zum Prüfen mit Einstellungen → Info auf dem anderen PC vergleichen",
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
  "Don't switch while a mouse button is held":
    "Nicht wechseln, solange eine Maustaste gedrückt ist",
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
  "Gap between screens that still counts as touching":
    "Abstand zwischen Bildschirmen, der noch als angrenzend gilt",
  "Heartbeat interval": "Heartbeat-Intervall",
  "Highlight the pointer": "Zeiger hervorheben",
  "How this PC appears on your other PCs":
    "So erscheint dieser PC auf deinen anderen PCs",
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
  "Natural scrolling, like a touchpad":
    "Natürliches Scrollen, wie auf einem Touchpad",
  "Needed to control windows of apps that run as administrator":
    "Nötig, um Fenster von Apps zu steuern, die als Administrator laufen",
  "Network adapter": "Netzwerkadapter",
  "Network round trip": "Netzwerk-Umlaufzeit",
  Off: "Aus",
  "Open on the phone": "Auf dem Telefon öffnen",
  "Optional. Connect to this address instead of discovering it.":
    "Optional. Mit dieser Adresse verbinden, statt sie zu suchen.",
  "Other PCs show this for this PC under Devices":
    "Andere PCs zeigen dies für diesen PC unter Geräte",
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
  "Save the current arrangement for this network":
    "Aktuelle Anordnung für dieses Netzwerk speichern",
  "Screen edge switching": "Wechsel an Bildschirmkanten",
  "Screenshots and copied images. Needs FlowKVM 0.3 or later on both PCs.":
    "Screenshots und kopierte Bilder. Benötigt FlowKVM 0.3 oder neuer auf beiden PCs.",
  "Scroll speed on this PC": "Scrollgeschwindigkeit auf diesem PC",
  "Security fingerprint": "Sicherheits-Fingerabdruck",
  "Settings and logs": "Einstellungen und Protokolle",
  "Share game controllers": "Gamecontroller teilen",
  "Shared clipboard": "Gemeinsame Zwischenablage",
  Shortcut: "Tastenkürzel",
  "Silence before a connection counts as lost":
    "Stille, bevor eine Verbindung als verloren gilt",
  "Silence before a controlled PC releases every held key":
    "Stille, bevor ein gesteuerter PC alle gedrückten Tasten loslässt",
  "Some settings are managed by your organization":
    "Einige Einstellungen werden von deiner Organisation verwaltet",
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
  "Turn it on to see the address and PIN":
    "Einschalten, um Adresse und PIN zu sehen",
  "Turns it on and off from anywhere. Leave empty for none.":
    "Schaltet es von überall ein und aus. Leer lassen für keines.",
  Type: "Typ",
  "Update automatically": "Automatisch aktualisieren",
  "Use whichever keyboard and mouse you touch":
    "Die Tastatur und Maus nutzen, die du berührst",
  "When PCs can't find each other automatically (VPNs, guest or segmented networks)":
    "Wenn sich PCs nicht automatisch finden (VPNs, Gast- oder getrennte Netzwerke)",
  "When the pointer crosses to another PC":
    "Wenn der Zeiger zu einem anderen PC wechselt",
  "Where FlowKVM listens and announces this PC":
    "Wo FlowKVM lauscht und diesen PC ankündigt",
  "While a full-screen app is in front": "Solange eine Vollbild-App vorne ist",
  "While connected, pauses Wi-Fi power saving and background scans that cause lag spikes. Uses a little more battery.":
    "Pausiert während der Verbindung WLAN-Energiesparen und Hintergrundsuchen, die Ruckler verursachen. Braucht etwas mehr Akku.",
  "While you use any of your PCs, the connected ones don't go to sleep or turn their screens off":
    "Solange du einen deiner PCs nutzt, gehen die verbundenen nicht in den Ruhezustand und lassen den Bildschirm an",
  "Wi-Fi low latency": "WLAN mit geringer Latenz",
  "Wi-Fi signal": "WLAN-Signal",
  Language: "Sprache",
  "The app's language": "Sprache der App",
  "Same as the system": "Wie das System",
  "Dim the other screens": "Andere Bildschirme abdunkeln",
  "Find my pointer": "Zeiger finden",
  "Show where the pointer will go": "Zeigen, wohin der Zeiger geht",
  "Hot corners": "Aktive Ecken",
  "Type on all PCs": "Auf allen PCs tippen",
  "Clipboard history": "Zwischenablage-Verlauf",
  "Key mappings": "Tastenbelegung",
  "UAC prompts and the sign-in screen": "UAC-Abfragen und Anmeldebildschirm",
  "Sleep and shut down with the other PCs":
    "Mit den anderen PCs schlafen und herunterfahren",
  "While one of these apps is in front": "Solange eine dieser Apps vorne ist",
  "Screens off together": "Bildschirme gemeinsam aus",
  "When the PC you're using starts its screen saver or turns its screen off, the connected PCs turn theirs off too. A PC someone is using keeps its screen on.": "Startet der PC, den du benutzt, seinen Bildschirmschoner oder schaltet den Bildschirm aus, schalten die verbundenen PCs ihre Bildschirme auch aus. Ein PC, an dem gerade jemand arbeitet, bleibt an.",
  "Synced": "Synchronisiert",
  "Stays the same on every connected PC: change it on any of them and the others follow.": "Auf allen verbundenen PCs gleich: Änderst du es auf einem, folgen die anderen.",
  "Full-screen apps under Wayland": "Vollbild-Apps unter Wayland",
  "Set up again": "Erneut einrichten",
  "Notifications from other PCs": "Benachrichtigungen von anderen PCs",
};

const es: Dict = {
  "Moving between PCs": "Moverse entre PCs",
  "Working across PCs": "Trabajar entre PCs",
  "Clipboard and files": "Portapapeles y archivos",
  "Sound and game controllers": "Sonido y mandos",
  "Phone, scripts and automation": "Teléfono, scripts y automatización",
  "Find a setting": "Buscar un ajuste",
  "Clear the search": "Borrar la búsqueda",
  "All PCs": "Todos los PCs",
  "Set on the PC that shares its keyboard and mouse; the PCs it controls follow it.":
    "Se ajusta en el PC que comparte teclado y ratón; los PCs que controla lo siguen.",
  "Drag files to another PC": "Arrastrar archivos a otro PC",
  "PCs on other networks": "PCs en otras redes",
  Test: "Probar",
  Copy: "Copiar",
  Copied: "Copiado",
  Show: "Mostrar",
  Hide: "Ocultar",
  "New token": "Nuevo token",
  "Set up": "Configurar",
  Ready: "Listo",
  None: "Ninguno",
  Battery: "Batería",
  charging: "cargando",
  "Not what you're looking for? Try another word, or clear the search.":
    "¿No lo encuentras? Prueba otra palabra o borra la búsqueda.",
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
  "Bigger copies are skipped (on either PC).":
    "Las copias más grandes se omiten (en cualquiera de los PC).",
  "Bold, links and tables copied from a browser or Word keep their look. Needs FlowKVM 0.7 on both PCs.":
    "La negrita, los enlaces y las tablas copiados de un navegador o de Word conservan su aspecto. Requiere FlowKVM 0.7 en ambos PC.",
  "Both keyboards and mice work both ways":
    "Ambos teclados y ratones funcionan en los dos sentidos",
  "Brings the pointer back to this PC and releases every key, from anywhere":
    "Devuelve el puntero a este PC y suelta todas las teclas, desde cualquier lugar",
  "Check every few hours and download new versions in the background. You choose when to restart.":
    "Comprueba cada pocas horas y descarga las nuevas versiones en segundo plano. Tú eliges cuándo reiniciar.",
  "Closing the window leaves FlowKVM in the system tray, still sharing":
    "Al cerrar la ventana, FlowKVM sigue en la bandeja del sistema compartiendo",
  "Command line": "Línea de comandos",
  "Compare with Settings → About on that PC to verify it":
    "Compáralo con Configuración → Acerca de en ese PC para verificarlo",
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
  "Don't switch while a mouse button is held":
    "No cambiar mientras se mantiene pulsado un botón del ratón",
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
  "Gap between screens that still counts as touching":
    "Separación entre pantallas que aún cuenta como contigua",
  "Heartbeat interval": "Intervalo de latido",
  "Highlight the pointer": "Resaltar el puntero",
  "How this PC appears on your other PCs":
    "Cómo aparece este PC en tus otros PC",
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
  "Natural scrolling, like a touchpad":
    "Desplazamiento natural, como en un panel táctil",
  "Needed to control windows of apps that run as administrator":
    "Necesario para controlar ventanas de apps que se ejecutan como administrador",
  "Network adapter": "Adaptador de red",
  "Network round trip": "Ida y vuelta por la red",
  Off: "Desactivado",
  "Open on the phone": "Abrir en el teléfono",
  "Optional. Connect to this address instead of discovering it.":
    "Opcional. Conectar a esta dirección en lugar de buscarla.",
  "Other PCs show this for this PC under Devices":
    "Los otros PC muestran esto para este PC en Dispositivos",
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
  "Save the current arrangement for this network":
    "Guardar la disposición actual para esta red",
  "Screen edge switching": "Cambio por los bordes de pantalla",
  "Screenshots and copied images. Needs FlowKVM 0.3 or later on both PCs.":
    "Capturas e imágenes copiadas. Requiere FlowKVM 0.3 o posterior en ambos PC.",
  "Scroll speed on this PC": "Velocidad de desplazamiento en este PC",
  "Security fingerprint": "Huella de seguridad",
  "Settings and logs": "Configuración y registros",
  "Share game controllers": "Compartir mandos de juego",
  "Shared clipboard": "Portapapeles compartido",
  Shortcut: "Atajo",
  "Silence before a connection counts as lost":
    "Silencio antes de dar por perdida una conexión",
  "Silence before a controlled PC releases every held key":
    "Silencio antes de que un PC controlado suelte todas las teclas",
  "Some settings are managed by your organization":
    "Tu organización administra algunas opciones",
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
  "Turn it on to see the address and PIN":
    "Actívalo para ver la dirección y el PIN",
  "Turns it on and off from anywhere. Leave empty for none.":
    "Lo activa y desactiva desde cualquier lugar. Déjalo vacío para ninguno.",
  Type: "Tipo",
  "Update automatically": "Actualizar automáticamente",
  "Use whichever keyboard and mouse you touch":
    "Usar el teclado y el ratón que toques",
  "When PCs can't find each other automatically (VPNs, guest or segmented networks)":
    "Cuando los PC no se encuentran solos (VPN, redes de invitados o segmentadas)",
  "When the pointer crosses to another PC": "Cuando el puntero pasa a otro PC",
  "Where FlowKVM listens and announces this PC":
    "Dónde escucha FlowKVM y anuncia este PC",
  "While a full-screen app is in front":
    "Mientras haya una app a pantalla completa delante",
  "While connected, pauses Wi-Fi power saving and background scans that cause lag spikes. Uses a little more battery.":
    "Mientras está conectado, pausa el ahorro de energía del Wi-Fi y las búsquedas en segundo plano que causan tirones. Gasta algo más de batería.",
  "While you use any of your PCs, the connected ones don't go to sleep or turn their screens off":
    "Mientras usas cualquiera de tus PC, los conectados no se suspenden ni apagan la pantalla",
  "Wi-Fi low latency": "Wi-Fi de baja latencia",
  "Wi-Fi signal": "Señal Wi-Fi",
  Language: "Idioma",
  "The app's language": "Idioma de la aplicación",
  "Same as the system": "Igual que el sistema",
  "Dim the other screens": "Atenuar las otras pantallas",
  "Find my pointer": "Encontrar el puntero",
  "Show where the pointer will go": "Mostrar adónde irá el puntero",
  "Hot corners": "Esquinas activas",
  "Type on all PCs": "Escribir en todos los PC",
  "Clipboard history": "Historial del portapapeles",
  "Key mappings": "Asignación de teclas",
  "UAC prompts and the sign-in screen":
    "Avisos de UAC y pantalla de inicio de sesión",
  "Sleep and shut down with the other PCs":
    "Suspender y apagar con los otros PC",
  "While one of these apps is in front":
    "Mientras una de estas apps esté delante",
  "Screens off together": "Apagar pantallas juntas",
  "When the PC you're using starts its screen saver or turns its screen off, the connected PCs turn theirs off too. A PC someone is using keeps its screen on.": "Cuando el PC que usas inicia el protector de pantalla o apaga la pantalla, los PC conectados también apagan la suya. Un PC que alguien está usando mantiene la pantalla encendida.",
  "Synced": "Sincronizado",
  "Stays the same on every connected PC: change it on any of them and the others follow.": "Igual en todos los PC conectados: cámbialo en cualquiera y los demás lo siguen.",
  "Full-screen apps under Wayland": "Apps a pantalla completa en Wayland",
  "Set up again": "Configurar de nuevo",
  "Notifications from other PCs": "Notificaciones de otros PC",
};

const fr: Dict = {
  "Moving between PCs": "Passer d'un PC à l'autre",
  "Working across PCs": "Travailler sur plusieurs PC",
  "Clipboard and files": "Presse-papiers et fichiers",
  "Sound and game controllers": "Son et manettes",
  "Phone, scripts and automation": "Téléphone, scripts et automatisation",
  "Find a setting": "Chercher un réglage",
  "Clear the search": "Effacer la recherche",
  "All PCs": "Tous les PC",
  "Set on the PC that shares its keyboard and mouse; the PCs it controls follow it.":
    "Se règle sur le PC qui partage son clavier et sa souris ; les PC qu'il contrôle suivent.",
  "Drag files to another PC": "Glisser des fichiers vers un autre PC",
  "PCs on other networks": "PC sur d'autres réseaux",
  Test: "Tester",
  Copy: "Copier",
  Copied: "Copié",
  Show: "Afficher",
  Hide: "Masquer",
  "New token": "Nouveau jeton",
  "Set up": "Configurer",
  Ready: "Prêt",
  None: "Aucun",
  Battery: "Batterie",
  charging: "en charge",
  "Not what you're looking for? Try another word, or clear the search.":
    "Pas ce que vous cherchez ? Essayez un autre mot ou effacez la recherche.",
  Home: "Accueil",
  Devices: "Appareils",
  "Screen layout": "Disposition des écrans",
  Diagnostics: "Diagnostic",
  Settings: "Réglages",
  Pages: "Pages",
  Main: "Principal",
  "Release control": "Reprendre le contrôle",
  "Stay on this PC": "Rester sur ce PC",
  "Staying on this PC": "Reste sur ce PC",
  About: "À propos",
  Advanced: "Avancé",
  "Arrangements and automation": "Dispositions et automatisation",
  "Available on your network": "Disponibles sur votre réseau",
  Clipboard: "Presse-papiers",
  "Finish setting up this PC": "Terminer la configuration de ce PC",
  "Keyboard and mouse": "Clavier et souris",
  "Latency breakdown": "Détail de la latence",
  Network: "Réseau",
  "Paired PCs": "PC associés",
  "Quick settings": "Réglages rapides",
  "This PC": "Ce PC",
  "A brief ring shows where the pointer is when it arrives on this PC from another one":
    "Un bref anneau montre le pointeur quand il arrive sur ce PC depuis un autre",
  "Absolute is precise for desktop work; relative suits games that read raw mouse input":
    "Absolu est précis pour le bureau ; relatif convient aux jeux qui lisent la souris brute",
  "Add a PC": "Ajouter un PC",
  Address: "Adresse",
  "Advanced network settings": "Réglages réseau avancés",
  "Arrangements per network": "Dispositions par réseau",
  "Battery and Wi-Fi": "Batterie et Wi-Fi",
  "Bigger copies are skipped (on either PC).":
    "Les copies plus grandes sont ignorées (sur l'un ou l'autre PC).",
  "Bold, links and tables copied from a browser or Word keep their look. Needs FlowKVM 0.7 on both PCs.":
    "Le gras, les liens et les tableaux copiés depuis un navigateur ou Word gardent leur aspect. Nécessite FlowKVM 0.7 sur les deux PC.",
  "Both keyboards and mice work both ways":
    "Les deux claviers et souris fonctionnent dans les deux sens",
  "Brings the pointer back to this PC and releases every key, from anywhere":
    "Ramène le pointeur sur ce PC et relâche toutes les touches, de n'importe où",
  "Check every few hours and download new versions in the background. You choose when to restart.":
    "Vérifier toutes les quelques heures et télécharger les nouvelles versions en arrière-plan. Vous choisissez quand redémarrer.",
  "Closing the window leaves FlowKVM in the system tray, still sharing":
    "Fermer la fenêtre laisse FlowKVM dans la zone de notification, toujours en partage",
  "Command line": "Ligne de commande",
  "Compare with Settings → About on that PC to verify it":
    "Comparez avec Réglages → À propos sur ce PC pour le vérifier",
  "Connect manually": "Se connecter manuellement",
  "Connected for": "Connecté depuis",
  "Connection port": "Port de connexion",
  "Connection timeout": "Délai de connexion",
  "Copy on one PC and paste on the other: text, pictures and files. Sent over the encrypted connection.":
    "Copiez sur un PC et collez sur l'autre : texte, images et fichiers. Envoyés par la connexion chiffrée.",
  "Corner dead zone": "Zone morte des coins",
  "Corners stay on this PC, so Start and window buttons are easy to hit":
    "Les coins restent sur ce PC : Démarrer et les boutons des fenêtres sont faciles à atteindre",
  "Ctrl and Cmd on a Mac": "Ctrl et Cmd sur un Mac",
  "Diagnostics for a bug report": "Diagnostic pour un rapport de bug",
  "Don't switch while a mouse button is held":
    "Ne pas changer pendant qu'un bouton de la souris est enfoncé",
  "Downloads and release notes": "Téléchargements et notes de version",
  "Edge tolerance": "Tolérance des bords",
  "Estimated input delay": "Délai d'entrée estimé",
  "Events per second": "Événements par seconde",
  "Fewer accidental switches. Each PC can have its own rule under Devices.":
    "Moins de changements accidentels. Chaque PC peut avoir sa propre règle dans Appareils.",
  "Files and folders": "Fichiers et dossiers",
  "Find PCs automatically": "Trouver les PC automatiquement",
  "Fixed address of the other PC": "Adresse fixe de l'autre PC",
  "FlowKVM version": "Version de FlowKVM",
  "Games, videos and presentations keep the pointer on this PC":
    "Les jeux, vidéos et présentations gardent le pointeur sur ce PC",
  "Gap between screens that still counts as touching":
    "Écart entre écrans qui compte encore comme contigu",
  "Heartbeat interval": "Intervalle de pulsation",
  "Highlight the pointer": "Mettre le pointeur en évidence",
  "How this PC appears on your other PCs":
    "Comment ce PC apparaît sur vos autres PC",
  "Keep awake together": "Rester éveillés ensemble",
  "Keep running when closed": "Continuer après la fermeture",
  "Keep text formatting": "Garder la mise en forme du texte",
  "Key release safety": "Sécurité de relâchement des touches",
  "Largest picture or set of files":
    "Plus grande image ou ensemble de fichiers",
  "Largest text": "Plus grand texte",
  "Local API": "API locale",
  "Lock together": "Verrouiller ensemble",
  "Locking this PC locks the connected PCs too, and the other way round":
    "Verrouiller ce PC verrouille aussi les PC connectés, et inversement",
  "Log detail": "Niveau de détail des journaux",
  "Logs, settings (no keys) and connection statistics in one zip, saved in Downloads":
    "Journaux, réglages (sans clés) et statistiques de connexion dans un zip, enregistré dans Téléchargements",
  "Median over recent heartbeats": "Médiane des dernières pulsations",
  "Minimum time between two switches": "Temps minimum entre deux changements",
  Name: "Nom",
  "Natural scrolling, like a touchpad":
    "Défilement naturel, comme un pavé tactile",
  "Needed to control windows of apps that run as administrator":
    "Nécessaire pour contrôler les fenêtres d'applications lancées en administrateur",
  "Network adapter": "Carte réseau",
  "Network round trip": "Aller-retour réseau",
  Off: "Désactivé",
  "Open on the phone": "Ouvrir sur le téléphone",
  "Optional. Connect to this address instead of discovering it.":
    "Facultatif. Se connecter à cette adresse au lieu de la découvrir.",
  "Other PCs show this for this PC under Devices":
    "Les autres PC affichent ceci pour ce PC dans Appareils",
  Paired: "Associé",
  "Phone remote": "Télécommande téléphone",
  Pictures: "Images",
  "Pointer movement": "Mouvement du pointeur",
  "Pointer speed on this PC": "Vitesse du pointeur sur ce PC",
  "Ports, discovery and timeouts. Changing these restarts networking.":
    "Ports, découverte et délais. Les modifier redémarre le réseau.",
  "Reach screens across gaps": "Atteindre les écrans séparés par un espace",
  "Received files": "Fichiers reçus",
  "Reconnect automatically": "Se reconnecter automatiquement",
  "Reconnect paired PCs after sleep, network changes or restarts":
    "Reconnecter les PC associés après une veille, un changement de réseau ou un redémarrage",
  "Release shortcut": "Raccourci de libération",
  Requests: "Demandes",
  "Reverse scrolling": "Inverser le défilement",
  "Run commands": "Exécuter des commandes",
  "Run a command when the pointer moves to another PC, a PC connects or disconnects, or this PC is locked":
    "Exécuter une commande quand le pointeur passe sur un autre PC, qu'un PC se connecte ou se déconnecte, ou que ce PC est verrouillé",
  "Running as administrator": "Exécuté en administrateur",
  "Save the current arrangement for this network":
    "Enregistrer la disposition actuelle pour ce réseau",
  "Screen edge switching": "Changement par le bord de l'écran",
  "Screenshots and copied images. Needs FlowKVM 0.3 or later on both PCs.":
    "Captures d'écran et images copiées. Nécessite FlowKVM 0.3 ou plus récent sur les deux PC.",
  "Scroll speed on this PC": "Vitesse de défilement sur ce PC",
  "Security fingerprint": "Empreinte de sécurité",
  "Settings and logs": "Réglages et journaux",
  "Share game controllers": "Partager les manettes",
  "Shared clipboard": "Presse-papiers partagé",
  Shortcut: "Raccourci",
  "Silence before a connection counts as lost":
    "Silence avant qu'une connexion soit considérée comme perdue",
  "Silence before a controlled PC releases every held key":
    "Silence avant qu'un PC contrôlé relâche toutes les touches",
  "Some settings are managed by your organization":
    "Certains réglages sont gérés par votre organisation",
  "Sound follows the pointer": "Le son suit le pointeur",
  "Stops drags and window moves from crossing over by accident":
    "Empêche les glisser-déposer et déplacements de fenêtres de passer par accident",
  "Swap them so shortcuts use the same fingers: Ctrl+C here is Cmd+C on the Mac":
    "Les inverser pour que les raccourcis utilisent les mêmes doigts : Ctrl+C ici est Cmd+C sur le Mac",
  "Switch PCs with the keyboard": "Changer de PC avec le clavier",
  "Switch arrangement by network": "Changer de disposition selon le réseau",
  "Switch cooldown": "Délai entre changements",
  "TCP. Must match on both PCs.": "TCP. Doit être identique sur les deux PC.",
  "The phone asks for it once": "Le téléphone le demande une fois",
  "To cross onto this PC": "Pour passer sur ce PC",
  "To cross to another PC": "Pour passer sur un autre PC",
  "Turn it on to see the address and PIN":
    "Activez-le pour voir l'adresse et le PIN",
  "Turns it on and off from anywhere. Leave empty for none.":
    "L'active et le désactive de n'importe où. Laisser vide pour aucun.",
  Type: "Saisir",
  "Update automatically": "Mettre à jour automatiquement",
  "Use whichever keyboard and mouse you touch":
    "Utiliser le clavier et la souris que vous touchez",
  "When PCs can't find each other automatically (VPNs, guest or segmented networks)":
    "Quand les PC ne se trouvent pas tout seuls (VPN, réseaux invités ou segmentés)",
  "When the pointer crosses to another PC":
    "Quand le pointeur passe sur un autre PC",
  "Where FlowKVM listens and announces this PC":
    "Où FlowKVM écoute et annonce ce PC",
  "While a full-screen app is in front":
    "Pendant qu'une application plein écran est au premier plan",
  "While connected, pauses Wi-Fi power saving and background scans that cause lag spikes. Uses a little more battery.":
    "Pendant la connexion, suspend l'économie d'énergie du Wi-Fi et les recherches en arrière-plan qui causent des saccades. Consomme un peu plus de batterie.",
  "While you use any of your PCs, the connected ones don't go to sleep or turn their screens off":
    "Pendant que vous utilisez l'un de vos PC, les PC connectés ne se mettent pas en veille et n'éteignent pas leur écran",
  "Wi-Fi low latency": "Wi-Fi faible latence",
  "Wi-Fi signal": "Signal Wi-Fi",
  Language: "Langue",
  "The app's language": "La langue de l'application",
  "Same as the system": "Comme le système",
  "Dim the other screens": "Assombrir les autres écrans",
  "Find my pointer": "Trouver mon pointeur",
  "Show where the pointer will go": "Montrer où ira le pointeur",
  "Hot corners": "Coins actifs",
  "Type on all PCs": "Taper sur tous les PC",
  "Clipboard history": "Historique du presse-papiers",
  "Key mappings": "Correspondance des touches",
  "UAC prompts and the sign-in screen": "Invites UAC et écran de connexion",
  "Sleep and shut down with the other PCs":
    "Mettre en veille et éteindre avec les autres PC",
  "While one of these apps is in front":
    "Pendant qu'une de ces applications est au premier plan",
  "Screens off together": "Éteindre les écrans ensemble",
  "When the PC you're using starts its screen saver or turns its screen off, the connected PCs turn theirs off too. A PC someone is using keeps its screen on.": "Quand le PC que vous utilisez lance son économiseur d'écran ou éteint son écran, les PC connectés éteignent aussi le leur. Un PC en cours d'utilisation garde son écran allumé.",
  "Synced": "Synchronisé",
  "Stays the same on every connected PC: change it on any of them and the others follow.": "Identique sur tous les PC connectés : modifiez-le sur l'un d'eux et les autres suivent.",
  "Full-screen apps under Wayland": "Apps en plein écran sous Wayland",
  "Set up again": "Reconfigurer",
  "Notifications from other PCs": "Notifications des autres PC",
};

const pt: Dict = {
  "Moving between PCs": "Mudar entre PCs",
  "Working across PCs": "Trabalhar em vários PCs",
  "Clipboard and files": "Área de transferência e arquivos",
  "Sound and game controllers": "Som e controles de jogo",
  "Phone, scripts and automation": "Celular, scripts e automação",
  "Find a setting": "Procurar uma configuração",
  "Clear the search": "Limpar a busca",
  "All PCs": "Todos os PCs",
  "Set on the PC that shares its keyboard and mouse; the PCs it controls follow it.":
    "Configurado no PC que compartilha o teclado e o mouse; os PCs que ele controla seguem.",
  "Drag files to another PC": "Arrastar arquivos para outro PC",
  "PCs on other networks": "PCs em outras redes",
  Test: "Testar",
  Copy: "Copiar",
  Copied: "Copiado",
  Show: "Mostrar",
  Hide: "Ocultar",
  "New token": "Novo token",
  "Set up": "Configurar",
  Ready: "Pronto",
  None: "Nenhum",
  Battery: "Bateria",
  charging: "carregando",
  "Not what you're looking for? Try another word, or clear the search.":
    "Não é o que procura? Tente outra palavra ou limpe a busca.",
  Home: "Início",
  Devices: "Dispositivos",
  "Screen layout": "Disposição das telas",
  Diagnostics: "Diagnóstico",
  Settings: "Configurações",
  Pages: "Páginas",
  Main: "Principal",
  "Release control": "Retomar o controle",
  "Stay on this PC": "Ficar neste PC",
  "Staying on this PC": "Ficando neste PC",
  About: "Sobre",
  Advanced: "Avançado",
  "Arrangements and automation": "Disposições e automação",
  "Available on your network": "Disponíveis na sua rede",
  Clipboard: "Área de transferência",
  "Finish setting up this PC": "Terminar de configurar este PC",
  "Keyboard and mouse": "Teclado e mouse",
  "Latency breakdown": "Detalhes da latência",
  Network: "Rede",
  "Paired PCs": "PCs pareados",
  "Quick settings": "Configurações rápidas",
  "This PC": "Este PC",
  "A brief ring shows where the pointer is when it arrives on this PC from another one":
    "Um anel rápido mostra o ponteiro quando ele chega a este PC vindo de outro",
  "Absolute is precise for desktop work; relative suits games that read raw mouse input":
    "Absoluto é preciso para trabalho; relativo serve para jogos que leem o mouse bruto",
  "Add a PC": "Adicionar um PC",
  Address: "Endereço",
  "Advanced network settings": "Configurações de rede avançadas",
  "Arrangements per network": "Disposições por rede",
  "Battery and Wi-Fi": "Bateria e Wi-Fi",
  "Bigger copies are skipped (on either PC).":
    "Cópias maiores são ignoradas (em qualquer um dos PCs).",
  "Bold, links and tables copied from a browser or Word keep their look. Needs FlowKVM 0.7 on both PCs.":
    "Negrito, links e tabelas copiados de um navegador ou do Word mantêm a aparência. Requer FlowKVM 0.7 nos dois PCs.",
  "Both keyboards and mice work both ways":
    "Os dois teclados e mouses funcionam nos dois sentidos",
  "Brings the pointer back to this PC and releases every key, from anywhere":
    "Traz o ponteiro de volta a este PC e solta todas as teclas, de qualquer lugar",
  "Check every few hours and download new versions in the background. You choose when to restart.":
    "Verificar a cada poucas horas e baixar novas versões em segundo plano. Você escolhe quando reiniciar.",
  "Closing the window leaves FlowKVM in the system tray, still sharing":
    "Fechar a janela deixa o FlowKVM na bandeja do sistema, ainda compartilhando",
  "Command line": "Linha de comando",
  "Compare with Settings → About on that PC to verify it":
    "Compare com Configurações → Sobre naquele PC para verificar",
  "Connect manually": "Conectar manualmente",
  "Connected for": "Conectado há",
  "Connection port": "Porta de conexão",
  "Connection timeout": "Tempo limite de conexão",
  "Copy on one PC and paste on the other: text, pictures and files. Sent over the encrypted connection.":
    "Copie em um PC e cole no outro: texto, imagens e arquivos. Enviados pela conexão criptografada.",
  "Corner dead zone": "Zona morta dos cantos",
  "Corners stay on this PC, so Start and window buttons are easy to hit":
    "Os cantos ficam neste PC, assim Iniciar e os botões das janelas são fáceis de acertar",
  "Ctrl and Cmd on a Mac": "Ctrl e Cmd em um Mac",
  "Diagnostics for a bug report": "Diagnóstico para um relatório de erro",
  "Don't switch while a mouse button is held":
    "Não mudar enquanto um botão do mouse estiver pressionado",
  "Downloads and release notes": "Downloads e notas da versão",
  "Edge tolerance": "Tolerância das bordas",
  "Estimated input delay": "Atraso de entrada estimado",
  "Events per second": "Eventos por segundo",
  "Fewer accidental switches. Each PC can have its own rule under Devices.":
    "Menos mudanças acidentais. Cada PC pode ter a própria regra em Dispositivos.",
  "Files and folders": "Arquivos e pastas",
  "Find PCs automatically": "Encontrar PCs automaticamente",
  "Fixed address of the other PC": "Endereço fixo do outro PC",
  "FlowKVM version": "Versão do FlowKVM",
  "Games, videos and presentations keep the pointer on this PC":
    "Jogos, vídeos e apresentações mantêm o ponteiro neste PC",
  "Gap between screens that still counts as touching":
    "Espaço entre telas que ainda conta como encostadas",
  "Heartbeat interval": "Intervalo de pulsação",
  "Highlight the pointer": "Destacar o ponteiro",
  "How this PC appears on your other PCs":
    "Como este PC aparece nos seus outros PCs",
  "Keep awake together": "Ficar acordados juntos",
  "Keep running when closed": "Continuar rodando ao fechar",
  "Keep text formatting": "Manter a formatação do texto",
  "Key release safety": "Segurança ao soltar teclas",
  "Largest picture or set of files": "Maior imagem ou conjunto de arquivos",
  "Largest text": "Maior texto",
  "Local API": "API local",
  "Lock together": "Bloquear juntos",
  "Locking this PC locks the connected PCs too, and the other way round":
    "Bloquear este PC bloqueia também os PCs conectados, e vice-versa",
  "Log detail": "Detalhe dos registros",
  "Logs, settings (no keys) and connection statistics in one zip, saved in Downloads":
    "Registros, configurações (sem chaves) e estatísticas de conexão em um zip, salvo em Downloads",
  "Median over recent heartbeats": "Mediana das últimas pulsações",
  "Minimum time between two switches": "Tempo mínimo entre duas mudanças",
  Name: "Nome",
  "Natural scrolling, like a touchpad": "Rolagem natural, como um touchpad",
  "Needed to control windows of apps that run as administrator":
    "Necessário para controlar janelas de apps executados como administrador",
  "Network adapter": "Adaptador de rede",
  "Network round trip": "Ida e volta na rede",
  Off: "Desligado",
  "Open on the phone": "Abrir no celular",
  "Optional. Connect to this address instead of discovering it.":
    "Opcional. Conectar a este endereço em vez de descobri-lo.",
  "Other PCs show this for this PC under Devices":
    "Os outros PCs mostram isto para este PC em Dispositivos",
  Paired: "Pareado",
  "Phone remote": "Controle pelo celular",
  Pictures: "Imagens",
  "Pointer movement": "Movimento do ponteiro",
  "Pointer speed on this PC": "Velocidade do ponteiro neste PC",
  "Ports, discovery and timeouts. Changing these restarts networking.":
    "Portas, descoberta e tempos limite. Alterá-los reinicia a rede.",
  "Reach screens across gaps": "Alcançar telas separadas por um espaço",
  "Received files": "Arquivos recebidos",
  "Reconnect automatically": "Reconectar automaticamente",
  "Reconnect paired PCs after sleep, network changes or restarts":
    "Reconectar os PCs pareados após suspensão, mudanças de rede ou reinícios",
  "Release shortcut": "Atalho de liberação",
  Requests: "Pedidos",
  "Reverse scrolling": "Inverter a rolagem",
  "Run commands": "Executar comandos",
  "Run a command when the pointer moves to another PC, a PC connects or disconnects, or this PC is locked":
    "Executar um comando quando o ponteiro passa para outro PC, um PC conecta ou desconecta, ou este PC é bloqueado",
  "Running as administrator": "Executando como administrador",
  "Save the current arrangement for this network":
    "Salvar a disposição atual para esta rede",
  "Screen edge switching": "Mudança pela borda da tela",
  "Screenshots and copied images. Needs FlowKVM 0.3 or later on both PCs.":
    "Capturas de tela e imagens copiadas. Requer FlowKVM 0.3 ou posterior nos dois PCs.",
  "Scroll speed on this PC": "Velocidade de rolagem neste PC",
  "Security fingerprint": "Impressão digital de segurança",
  "Settings and logs": "Configurações e registros",
  "Share game controllers": "Compartilhar controles de jogo",
  "Shared clipboard": "Área de transferência compartilhada",
  Shortcut: "Atalho",
  "Silence before a connection counts as lost":
    "Silêncio antes de uma conexão contar como perdida",
  "Silence before a controlled PC releases every held key":
    "Silêncio antes de um PC controlado soltar todas as teclas",
  "Some settings are managed by your organization":
    "Algumas configurações são gerenciadas pela sua organização",
  "Sound follows the pointer": "O som segue o ponteiro",
  "Stops drags and window moves from crossing over by accident":
    "Impede que arrastes e movimentos de janelas passem por acidente",
  "Swap them so shortcuts use the same fingers: Ctrl+C here is Cmd+C on the Mac":
    "Trocar para que os atalhos usem os mesmos dedos: Ctrl+C aqui é Cmd+C no Mac",
  "Switch PCs with the keyboard": "Mudar de PC com o teclado",
  "Switch arrangement by network": "Mudar a disposição conforme a rede",
  "Switch cooldown": "Intervalo entre mudanças",
  "TCP. Must match on both PCs.": "TCP. Deve ser igual nos dois PCs.",
  "The phone asks for it once": "O celular pede uma vez",
  "To cross onto this PC": "Para passar para este PC",
  "To cross to another PC": "Para passar para outro PC",
  "Turn it on to see the address and PIN": "Ative para ver o endereço e o PIN",
  "Turns it on and off from anywhere. Leave empty for none.":
    "Liga e desliga de qualquer lugar. Deixe vazio para nenhum.",
  Type: "Digitar",
  "Update automatically": "Atualizar automaticamente",
  "Use whichever keyboard and mouse you touch":
    "Usar o teclado e o mouse que você tocar",
  "When PCs can't find each other automatically (VPNs, guest or segmented networks)":
    "Quando os PCs não se encontram sozinhos (VPNs, redes de convidados ou segmentadas)",
  "When the pointer crosses to another PC":
    "Quando o ponteiro passa para outro PC",
  "Where FlowKVM listens and announces this PC":
    "Onde o FlowKVM escuta e anuncia este PC",
  "While a full-screen app is in front":
    "Enquanto um app em tela cheia estiver à frente",
  "While connected, pauses Wi-Fi power saving and background scans that cause lag spikes. Uses a little more battery.":
    "Enquanto conectado, pausa a economia de energia do Wi-Fi e as buscas em segundo plano que causam travadas. Gasta um pouco mais de bateria.",
  "While you use any of your PCs, the connected ones don't go to sleep or turn their screens off":
    "Enquanto você usa qualquer um dos seus PCs, os conectados não suspendem nem desligam a tela",
  "Wi-Fi low latency": "Wi-Fi de baixa latência",
  "Wi-Fi signal": "Sinal Wi-Fi",
  Language: "Idioma",
  "The app's language": "O idioma do app",
  "Same as the system": "Igual ao sistema",
  "Dim the other screens": "Escurecer as outras telas",
  "Find my pointer": "Encontrar o ponteiro",
  "Show where the pointer will go": "Mostrar para onde o ponteiro vai",
  "Hot corners": "Cantos ativos",
  "Type on all PCs": "Digitar em todos os PCs",
  "Clipboard history": "Histórico da área de transferência",
  "Key mappings": "Mapeamento de teclas",
  "UAC prompts and the sign-in screen": "Avisos do UAC e tela de entrada",
  "Sleep and shut down with the other PCs":
    "Suspender e desligar com os outros PCs",
  "While one of these apps is in front":
    "Enquanto um destes apps estiver à frente",
  "Screens off together": "Desligar telas juntas",
  "When the PC you're using starts its screen saver or turns its screen off, the connected PCs turn theirs off too. A PC someone is using keeps its screen on.": "Quando o PC que você está usando inicia o protetor de tela ou desliga a tela, os PCs conectados também desligam a deles. Um PC em uso mantém a tela ligada.",
  "Synced": "Sincronizado",
  "Stays the same on every connected PC: change it on any of them and the others follow.": "Igual em todos os PCs conectados: altere em qualquer um e os outros acompanham.",
  "Full-screen apps under Wayland": "Apps em tela cheia no Wayland",
  "Set up again": "Configurar de novo",
  "Notifications from other PCs": "Notificações de outros PCs",
};

export const LANGUAGES: { value: string; label: string }[] = [
  { value: "", label: "Same as the system" },
  { value: "en", label: "English" },
  { value: "de", label: "Deutsch" },
  { value: "es", label: "Español" },
  { value: "fr", label: "Français" },
  { value: "it", label: "Italiano" },
  { value: "nl", label: "Nederlands" },
  { value: "pl", label: "Polski" },
  { value: "pt", label: "Português" },
  { value: "ja", label: "日本語" },
  { value: "zh", label: "简体中文" },
];

const DICTS: Record<string, Dict> = { de, es, fr, it, nl, pl, pt, ja, zh };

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
