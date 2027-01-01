# Security / Sécurité

[English](#english) · [Français](#français)

## English

### Report a security problem

If you find a flaw that could harm Shirokap users, please **do not open a public issue**: report it privately.

1. Open the [report form](https://github.com/Saishiiro/Shirokap/security/advisories/new) (or the **Security and quality** tab, then **Report a vulnerability**).
2. Say which version of Shirokap and Windows you use, what happens and how to reproduce it.

Only you and the author can read the report. Shirokap is made by one person in their free time: no response time is guaranteed, but these reports come first. Once the fix is released, the flaw can be made public, with your name if you like.

### Supported versions

Only the [latest release](https://github.com/Saishiiro/Shirokap/releases/latest) receives fixes.

### What to report here

- a way for another program to gain rights through Shirokap (apart from the known limit below);
- a file (image, GIF, video, settings) that makes Shirokap run code when it is opened or imported;
- a flaw in the download or the check of the video engine;
- captures or settings readable by someone who should not have access to them.

For anything else, a normal [issue](https://github.com/Saishiiro/Shirokap/issues) is the right place. That includes a sensitive window that shows in a capture: the lists in Settings > Privacy are there to prevent accidents but can't guarantee everything, and their limits are explained in the [README](https://github.com/Saishiiro/Shirokap#troubleshooting).

### Known limit

When Shirokap starts as administrator, a program already present on the PC can replace Shirokap's files and gain these rights. The option is off by default: only turn it on if you need it.

### Check a download

Every release lists the SHA-256 of its files. In PowerShell: `Get-FileHash .\file-name.exe`. The only official downloads are those of the [Releases](https://github.com/Saishiiro/Shirokap/releases) page.

---

## Français

### Signaler un problème de sécurité

Si tu trouves une faille qui pourrait nuire aux utilisateurs de Shirokap, **n'ouvre pas d'issue publique** : signale-la en privé.

1. Ouvre le [formulaire](https://github.com/Saishiiro/Shirokap/security/advisories/new) (ou l'onglet **Security and quality**, puis **Report a vulnerability**).
2. Indique ta version de Shirokap et de Windows, ce qui se passe et comment le reproduire.

Seuls toi et l'auteur pouvez lire le signalement. Shirokap est fait par une seule personne sur son temps libre : aucun délai n'est garanti, mais ces signalements passent en premier. Une fois la correction publiée, la faille peut être rendue publique, avec ton nom si tu le souhaites.

### Versions suivies

Seule la [dernière version](https://github.com/Saishiiro/Shirokap/releases/latest) reçoit des corrections.

### Ce qu'il faut signaler ici

- un moyen pour un autre programme d'obtenir des droits grâce à Shirokap (en dehors de la limite connue plus bas) ;
- un fichier (image, GIF, vidéo, réglages) qui fait exécuter du code à Shirokap quand on l'ouvre ou l'importe ;
- une faille dans le téléchargement ou la vérification du moteur vidéo ;
- des captures ou des réglages lisibles par quelqu'un qui ne devrait pas y avoir accès.

Pour tout le reste, une [issue](https://github.com/Saishiiro/Shirokap/issues) normale convient. C'est aussi le cas d'une fenêtre sensible qui apparaît dans une capture : les listes de Paramètres > Confidentialité sont là pour éviter les accidents mais ne garantissent pas tout, et leurs limites sont expliquées dans le [README](https://github.com/Saishiiro/Shirokap#en-cas-de-problème).

### Limite connue

Quand Shirokap démarre en tant qu'administrateur, un programme déjà présent sur le PC peut remplacer les fichiers de Shirokap et obtenir ces droits. L'option est désactivée par défaut : ne l'active que si tu en as besoin.

### Vérifier un téléchargement

Chaque version indique le SHA-256 de ses fichiers. Dans PowerShell : `Get-FileHash .\nom-du-fichier.exe`. Les seuls téléchargements officiels sont ceux de la page [Releases](https://github.com/Saishiiro/Shirokap/releases).
