# Print letters, labels or badges for a list of people

1. Make the publication for one person. For labels, badges or cards choose the size of **one** of them
   under **Page Design > Size**.
2. Choose **Mailings > Select Recipients > Use an Existing List**. Open a CSV or Excel list whose first row
   names the columns, or open a [vCard](https://datatracker.ietf.org/doc/html/rfc6350) (`.vcf`) exported
   from your contacts. You can also type recipients in **Edit Recipients**. To try a merge with
   sample recipients, start with the Event Postcard template.
3. Untick who should not get one. **Edit Recipients** sorts, filters and finds people listed twice.
4. Put the caret where something from the list belongs, and **Mailings > Insert Merge Field**. *Address
   Block* and *Greeting Line* leave no gaps where the list has none.
5. **Preview Results**, and step through them.
6. **Finish & Merge** prints, saves a PDF or makes a new publication with a page for each person.

Many small ones on one sheet: under **File > Print** choose *Multiple pages per sheet* as the layout.

## From your contacts

Each contact in a `.vcf` file becomes one row. Pubcraft reads names, organization, job title, the
first postal address, the first email address and the first phone number. Check the address and
email in **Edit Recipients** when a contact has more than one of either. For a list from Outlook,
export the contacts as a CSV and open the exported file.

## A different picture for everyone

Give the list a column with the file names, such as `ana.jpg`, and keep the pictures in the folder of the
list. **Insert Merge Field > Picture Named by**, and choose the column. The pictures are taken into the
publication.

## By e-mail

**Finish & Merge > Merge to E-mail** writes a message file for each person into a folder. The subject and
the text can hold fields such as `<<First Name>>`. Open a file in your mail program, look at it, and send it
there: Pubcraft sends nothing. Anyone without an address is left out, and the number is shown.

## The same block many times

A price list or directory, with the same block repeated down a page: **Insert > Catalog Pages**.
