# Terms of use

Last updated: 28 December 2026

SmartNestPro is free software. You can install it, use it for work, copy it, study it and change it without paying. This page is a short summary of your rights and duties. The legally binding text is version 3 of the GNU General Public License (GPL-3.0); where this summary and the licence differ, the licence applies.

## What you can do

- **Commercial use.** Use it free of charge in your workshop, factory or customer jobs. There is no limit on computers or users.
- **Your output is yours.** We have no rights in the nestings, DXF, PDF, label, quote or machine code files you make.
- **Copy and share.** You may pass the program on unchanged.
- **Change it.** You may read the source code and adapt it.

## If you distribute it

When you give the program or a modified version to someone else, you:

- use the same licence (GPL-3.0) and offer the source code,
- say what you changed and when,
- keep the licence text and the third-party notices,
- keep the copyright line and the "Powered by Ubden®" notice on the About page (GPL-3.0, section 7(b)).

## Names and trademarks

This licence grants no trademark rights in the names "Ubden®" and "SmartNestPro" or their logos (GPL-3.0, section 7(e)). If you distribute a modified version, give it another name and do not present it as our official release. Saying "based on SmartNestPro" is fine.

## Test machine code before you cut

The program creates toolpaths and G-code. Cutting machines can cause injury, fire and damage.

- We have not tried the bundled posts on a real machine; they were only checked by simulation.
- Try a new post, material or setting with a dry run first, then with a small part.
- Check sizes, units, the zero point and the safe height at the machine yourself.
- The program only sends files to a machine; it never starts the cut. The operator checks that the file on the machine is the right job and the right revision.
- "Started", "Stopped" and "Finished" on the shop floor screen are only records; they do not start or stop a machine and do not replace an emergency stop.
- The status read from a machine is for information only and may be late or wrong. "Idle" on the board does not mean that it is safe to approach the machine. Have a power meter fitted by a qualified electrician.
- The machine's safety rules and the operator's judgement always come before the program.

## Warranty and liability

The program is provided as is, without any warranty, to the extent permitted by law. Ubden and the contributors are not liable for damage arising from its use, including lost material, machine damage, downtime or lost profit (GPL-3.0, sections 15 and 16). Weights, times, costs and quote totals are calculated estimates; check them before you send them to a customer.

## Privacy

- Your drawings, projects, customers and company details stay on your computer. There are no accounts, no usage tracking and no advertising.
- The program goes online only with your permission: it asks GitHub whether there is a new version and, if you want, downloads it from there. The request contains no files or company details; as with any web request, GitHub sees your IP address. You can turn this off at any time.
- If you add a machine, a partner or a printer, the program passes the files you send to the address you typed and nowhere else. A package for a partner contains no prices; customer names go in only if you turn them on. Passwords are kept in the password vault of your computer. How the other side uses the files you send is their responsibility.
- If you turn on the shop floor screen, the program serves a small page on your local network. Only devices you approve can see it, the connection is encrypted, and nothing goes to the internet. Cutting, stop and scrap records are kept per machine; who made an entry is not stored. You decide how long records are kept. The program keeps the name and last connection time of each device until you remove it.
- If you turn on status reading for a machine, the program reads its state, the name of the running program, its progress and, if measured, its electricity from the address you typed. These are kept on your computer, per machine, for as long as you decide; who works at the machine is not read.
- If you set up an ERP connection, the program talks only to the address you typed, with the key you gave it. It reads orders, customer names, drawings and sheet stock; if you turn on writing, it sends good and scrapped quantities, material used, remnants, times and the nesting report. The key is kept in the password vault of your computer. Checking a record written to the ERP before you approve it, and following the terms of your ERP provider, is your responsibility. ERP names are trademarks of their owners; Ubden is not affiliated with or endorsed by them.
- In the browser demo your files do not leave the page either; all work is done inside the browser. The server that hosts the page only sees your visit.

## Third-party components

The program includes parts of other open source projects. The name, copyright and licence of each one are listed in the "Third-party notices" document.

## Support

Use [GitHub](https://github.com/ubden/smartnestpro/issues) for problems and ideas, and [support@ubden.com](mailto:support@ubden.com) for anything else. Support is voluntary; response times are not guaranteed.
