# Nutzungsbedingungen

Zuletzt aktualisiert: 28. Dezember 2026

SmartNestPro ist freie Software. Sie dürfen das Programm kostenlos installieren, beruflich einsetzen, kopieren, untersuchen und ändern. Diese Seite fasst Ihre Rechte und Pflichten kurz zusammen. Rechtlich verbindlich ist der Text der GNU General Public License, Version 3 (GPL-3.0); wo diese Zusammenfassung und die Lizenz voneinander abweichen, gilt die Lizenz.

## Was Sie dürfen

- **Gewerblich nutzen.** Setzen Sie das Programm kostenlos in Werkstatt, Fabrik oder Kundenaufträgen ein. Die Zahl der Rechner und Benutzer ist nicht begrenzt.
- **Ihre Ausgaben gehören Ihnen.** Wir haben keine Rechte an den Nestings, DXF-, PDF-, Etiketten-, Angebots- oder Maschinencode-Dateien, die Sie erstellen.
- **Kopieren und weitergeben.** Sie dürfen das Programm unverändert weitergeben.
- **Ändern.** Sie dürfen den Quellcode lesen und anpassen.

## Wenn Sie es weitergeben

Wenn Sie das Programm oder eine geänderte Fassung an andere geben,

- verwenden Sie dieselbe Lizenz (GPL-3.0) und bieten den Quellcode an,
- geben Sie an, was Sie wann geändert haben,
- behalten Sie den Lizenztext und die Hinweise zu Drittsoftware bei,
- behalten Sie die Copyright-Zeile und den Hinweis „Powered by Ubden®“ auf der Seite Über bei (GPL-3.0, Abschnitt 7(b)).

## Namen und Marken

Diese Lizenz gewährt keine Markenrechte an den Namen „Ubden®“ und „SmartNestPro“ oder ihren Logos (GPL-3.0, Abschnitt 7(e)). Wenn Sie eine geänderte Fassung weitergeben, geben Sie ihr einen anderen Namen und stellen Sie sie nicht als unsere offizielle Version dar. Der Hinweis „basiert auf SmartNestPro“ ist in Ordnung.

## Maschinencode vor dem Schneiden prüfen

Das Programm erzeugt Schneidwege und G-Code. Schneidmaschinen können Verletzungen, Brände und Schäden verursachen.

- Wir haben die mitgelieferten Postprozessoren an keiner echten Maschine erprobt; sie wurden nur in der Simulation geprüft.
- Probieren Sie einen neuen Postprozessor, ein neues Material oder eine neue Einstellung zuerst im Leerlauf und dann mit einem kleinen Teil.
- Prüfen Sie Maße, Einheiten, Nullpunkt und Sicherheitshöhe selbst an der Maschine.
- Das Programm überträgt nur Dateien an eine Maschine; es startet den Schnitt nie. Der Bediener prüft, ob die Datei auf der Maschine der richtige Auftrag und die richtige Revision ist.
- „Begonnen“, „Steht“ und „Fertig“ auf dem Werkstattbildschirm sind nur Aufzeichnungen; sie starten und stoppen keine Maschine und ersetzen keinen Not-Halt.
- Der von einer Maschine gelesene Zustand dient nur zur Information und kann verspätet oder falsch sein. „Leerlauf“ auf der Tafel bedeutet nicht, dass man sich der Maschine gefahrlos nähern kann. Lassen Sie einen Strommesser von einer Elektrofachkraft anschließen.
- Die Sicherheitsregeln der Maschine und das Urteil des Bedieners gehen dem Programm immer vor.

## Gewährleistung und Haftung

Das Programm wird im gesetzlich zulässigen Umfang so bereitgestellt, wie es ist, ohne jede Gewährleistung. Ubden und die Mitwirkenden haften nicht für Schäden aus der Nutzung, auch nicht für verlorenes Material, Maschinenschäden, Stillstand oder entgangenen Gewinn (GPL-3.0, Abschnitte 15 und 16). Gewichte, Zeiten, Kosten und Angebotssummen sind berechnete Schätzungen; prüfen Sie sie, bevor Sie sie an einen Kunden senden.

## Datenschutz

- Ihre Zeichnungen, Projekte, Kunden und Firmendaten bleiben auf Ihrem Rechner. Es gibt keine Konten, keine Nutzungserfassung und keine Werbung.
- Das Programm geht nur mit Ihrer Erlaubnis ins Internet: Es fragt GitHub, ob es eine neue Version gibt, und lädt sie auf Wunsch von dort herunter. Die Anfrage enthält keine Dateien oder Firmendaten; wie bei jedem Webzugriff sieht GitHub Ihre IP-Adresse. Sie können das jederzeit abschalten.
- Wenn Sie eine Maschine, einen Partner oder einen Drucker eintragen, übergibt das Programm die gesendeten Dateien nur an die eingegebene Adresse. Ein Paket für einen Partner enthält keine Preise; Kundennamen kommen nur hinein, wenn Sie es einschalten. Kennwörter liegen im Kennwortspeicher Ihres Rechners. Für die Verwendung der gesendeten Dateien ist die Gegenseite verantwortlich.
- Wenn Sie den Werkstattbildschirm einschalten, stellt das Programm in Ihrem lokalen Netz eine kleine Seite bereit. Nur von Ihnen bestätigte Geräte sehen sie, die Verbindung ist verschlüsselt, und nichts geht ins Internet. Aufzeichnungen zu Zuschnitt, Stillstand und Ausschuss werden je Maschine geführt; wer etwas eingetragen hat, wird nicht gespeichert. Wie lange sie aufbewahrt werden, bestimmen Sie. Name und letzte Verbindung jedes Geräts speichert das Programm, bis Sie das Gerät entfernen.
- Wenn Sie das Lesen des Zustands einer Maschine einschalten, liest das Programm von der eingegebenen Adresse den Zustand, den Namen des laufenden Programms, den Fortschritt und, falls gemessen, den Strom. Diese Angaben bleiben je Maschine auf Ihrem Rechner, so lange Sie es bestimmen; wer an der Maschine arbeitet, wird nicht gelesen.
- Wenn Sie eine ERP-Verbindung einrichten, spricht das Programm nur mit der eingegebenen Adresse und mit dem Schlüssel, den Sie ihm geben. Es liest Aufträge, Kundennamen, Zeichnungen und Plattenbestand; schalten Sie das Schreiben ein, sendet es Gutteile, Ausschuss, verbrauchtes Material, Reste, Zeiten und den Nestingbericht. Der Schlüssel liegt im Kennwortspeicher Ihres Rechners. Einen ins ERP geschriebenen Datensatz vor der Freigabe zu prüfen und die Bedingungen Ihres ERP-Anbieters einzuhalten, liegt in Ihrer Verantwortung. ERP-Namen sind Marken ihrer Inhaber; Ubden ist mit ihnen weder verbunden noch von ihnen empfohlen.
- Auch in der Browser-Demo verlassen Ihre Dateien die Seite nicht; die ganze Arbeit geschieht im Browser. Der Server, auf dem die Seite liegt, sieht nur Ihren Besuch.

## Bestandteile Dritter

Das Programm enthält Teile anderer quelloffener Projekte. Name, Copyright und Lizenz jedes Projekts stehen im Dokument „Hinweise zu Drittsoftware“.

## Support

Nutzen Sie [GitHub](https://github.com/ubden/smartnestpro/issues) für Probleme und Ideen und [support@ubden.com](mailto:support@ubden.com) für alles andere. Der Support ist freiwillig; Antwortzeiten werden nicht zugesichert.
