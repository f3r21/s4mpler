# Projects are self-contained folders

A Project is a folder `<Name>.s4mpler/` holding `project.json`, a `sources/` folder with every imported file copied byte for byte, and a `recordings/` folder. `project.json` carries an integer `schema_version`; every version bump ships a migration and a golden file of the previous version that must still load. Copying Sources costs disk space but keeps a Project intact when it is moved, renamed or shared.

## Considered Options

- References to the original files: smaller, but a moved or renamed file breaks the Project.
