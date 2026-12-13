<#
.SYNOPSIS
    Custom views: Create Custom View saves a view of the Application log as Event Viewer does
    (a file in ProgramData\Microsoft\Event Viewer\Views, whose query wevtutil runs), selected
    under Custom Views; Edit changes it in the same file; Export writes a copy; Delete asks,
    then removes it; Import brings the copy back as a new view, there again after a restart.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\admin.ps1')

$source = 'BevViewTest'
$shared = Join-Path $env:ProgramData 'Microsoft\Event Viewer\Views'
New-Item -ItemType Directory -Force $Pictures | Out-Null
$exported = Join-Path $Pictures 'exported view.xml'
Remove-Item $exported -ErrorAction SilentlyContinue
# The view files that name this test's views.
function View-Files { @(Get-ChildItem $shared -Filter *.xml -ErrorAction SilentlyContinue | Where-Object { (Get-Content $_.FullName -Raw) -like '*Bev test view*' }) }
function Tree-Menu([string]$Row, [string]$Item) {
    if (-not (Select-TreeItem $Row)) { throw "The tree has no row like '$Row'." }
    Key 0x5D
    Pick $Item
}
# What wevtutil finds with a view file's query: how many events.
function Query-Count([string]$File) {
    $query = Join-Path $Pictures 'query.xml'
    if ((Get-Content $File -Raw) -match '(?s)<QueryList>.*</QueryList>') { Set-Content $query $Matches[0] -Encoding Unicode } else { return -1 }
    # (It writes the events one after another, with no line between them.)
    [regex]::Matches((wevtutil qe $query /sq:true /f:xml) -join "`n", '<Event ').Count
}

Invoke-Run 'create, edit, export, delete and import' {
    Get-ChildItem $shared -Filter *.xml -ErrorAction SilentlyContinue | Where-Object { (Get-Content $_.FullName -Raw) -like '*Bev test view*' } | Remove-Item
    1..3 | ForEach-Object { eventcreate /L APPLICATION /T ERROR /SO $source /ID 901 /D "custom view test $_" | Out-Null }
    1..2 | ForEach-Object { eventcreate /L APPLICATION /T INFORMATION /SO $source /ID 902 /D "custom view test $_" | Out-Null }
    Start-App '/c:Application' 'Admin'
    Wait-Until { (Counts).Total -gt 0 } | Out-Null

    $name = Invoke-UiMenuItem -Id MoreButton -NameStartsWith 'Create Custom View'
    Check ((Wait-Until { (Dialog).Current.Name -eq 'Create Custom View' } 5) -and (Get-UiValue -Id Logs) -eq 'Application') "the More menu's '$name' opens Create Custom View for the open log ('$(Get-UiValue -Id Logs)')"
    Set-UiValue -Id Name -Value 'Bev test view'
    Set-UiValue -Id Desc -Value 'The test''s errors'
    Set-UiValue -Id Ids -Value '901'
    Shot 'create view'
    Close-AppDialog -Button Primary
    Check ((Wait-Until { (Name 'ViewTitle') -eq 'Bev test view' } 10) -and (Tree-Selected) -like 'Bev test view*') "Save opens it, selected under Custom Views ('$(Tree-Selected)')"
    Check (Wait-Shown 3 15) "it shows the three events it asks for ($((Counts).Text))"
    $files = View-Files
    Check ($files.Count -eq 1) "it is saved where Event Viewer keeps views ($(($files | ForEach-Object FullName) -join ', '))"
    if ($files.Count -ne 1) { return }
    $file = $files[0].FullName
    Check ((Query-Count $file) -eq 3) "wevtutil runs the file's query: $(Query-Count $file) events"

    Tree-Menu 'Bev test view*' 'Edit Custom View*'
    Check ((Wait-Until { (Dialog).Current.Name -eq 'Edit Custom View' } 5) -and (Get-UiValue -Id Name) -eq 'Bev test view' -and (Get-UiValue -Id Ids) -eq '901') "Edit Custom View has its name and filter ('$(Get-UiValue -Id Name)', '$(Get-UiValue -Id Ids)')"
    Set-UiValue -Id Name -Value 'Bev test view 2'
    Set-UiValue -Id Ids -Value '901, 902'
    Close-AppDialog -Button Primary
    Check ((Wait-Until { (Name 'ViewTitle') -eq 'Bev test view 2' } 10) -and (Wait-Shown 5 15)) "Save shows the changed view: 5 events ('$(Name 'ViewTitle')', $((Counts).Text))"
    Check ((View-Files).Count -eq 1 -and (Get-Content $file -Raw) -like '*Bev test view 2*' -and (Query-Count $file) -eq 5) 'in the same file, whose query now finds 5'

    Tree-Menu 'Bev test view 2*' 'Export Custom View*'
    Check ((Find-FileDialog) -ne [IntPtr]::Zero -and (File-DialogTitle) -eq 'Export Custom View' -and (File-DialogName) -eq 'Bev test view 2') "Export asks where, with the view's name ('$(File-DialogName)')"
    Use-FileDialog $exported
    Check ((Test-Path $exported) -and ([xml](Get-Content $exported -Raw)).ViewerConfig.QueryConfig.QueryNode.Name -eq 'Bev test view 2') 'it writes the view as Event Viewer would'

    Tree-Menu 'Bev test view 2*' 'Delete'
    # (The quotation marks by their codes: Windows PowerShell reads this file as ANSI.)
    $asks = "Delete the custom view $([char]0x201C)Bev test view 2$([char]0x201D)?"
    Check ((Wait-Until { (Dialog).Current.Name -eq 'Delete Custom View' } 5) -and (Dialog-Text) -like "*$asks*") 'Delete asks first' (Dialog-Text)
    Close-AppDialog -Button Primary
    Check ((Wait-Until { -not (Tree-Item 'Bev test view*') } 5) -and (View-Files).Count -eq 0 -and -not (Test-Path $file)) 'then takes it off the tree and deletes its file'

    Tree-Menu 'Custom Views*' 'Import Custom View*'
    Use-FileDialog $exported
    Check ((Wait-Until { (Name 'ViewTitle') -eq 'Bev test view 2' } 10) -and (Wait-Shown 5 15)) "Import brings it back, opened ($((Counts).Text))"
    Check ((View-Files).Count -eq 1) "as a view of its own again ($(((View-Files) | ForEach-Object Name) -join ', '))"
    Stop-App

    Start-App '' 'Admin'
    if (Wait-Until { Tree-Item 'Custom Views, collapsed' } 5) { Select-TreeItem 'Custom Views*' | Out-Null; Key 0x27 }
    Check (Wait-Until { Tree-Item 'Bev test view 2*' } 10) 'after a restart it is under Custom Views'
    Tree-Menu 'Bev test view 2*' 'Delete'
    Close-AppDialog -Button Primary
    Check (Wait-Until { (View-Files).Count -eq 0 } 5) 'and deleted again, to leave nothing behind'
}

Complete-Test
