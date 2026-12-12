/* eslint max-lines: ["error", 432] */
import { ChangeDetectionStrategy, Component, DestroyRef, HostListener, OnInit, computed, effect, inject, signal } from '@angular/core';
import { TranslocoPipe } from '@jsverse/transloco';
import { takeUntilDestroyed } from '@angular/core/rxjs-interop';
import { ActivatedRoute, Router } from '@angular/router';
import { distinctUntilChanged, map } from 'rxjs';

import { MeetingsFacade } from '../../../application/facades/meetings.facade';
import { SystemAudioGuardFacade } from '../../../application/facades/system-audio-guard.facade';
import { SummaryResumeFacade } from '../../../application/facades/summary-resume.facade';
import type { CaptureSource } from '../../../core/models/capture-source.model';
import type { FolderId } from '../../../core/models/folder.model';
import type { MeetingId } from '../../../core/models/meeting.model';
import { toMeetingId } from '../../../core/models/meeting.model';
import type { MeetingExportFormat } from '../../../core/ports/meeting-repository.port';
import { AttributionComponent } from '../../components/attribution/attribution.component';
import type { SummaryEdit, SummaryLoadRequest } from '../../components/meeting-detail-pane/meeting-detail-pane.component';
import { MeetingDetailPaneComponent } from '../../components/meeting-detail-pane/meeting-detail-pane.component';
import type { MeetingDragMoveRequest } from '../../components/meeting-sidebar/meeting-sidebar.component';
import { MeetingSidebarComponent } from '../../components/meeting-sidebar/meeting-sidebar.component';
import { RecordControlComponent } from '../../components/record-control/record-control.component';
import { TemplatePromptDialogComponent } from '../../components/template-prompt-dialog/template-prompt-dialog.component';
import { CombinedReportComponent } from '../../components/combined-report/combined-report.component';
import { PastedSummariesComponent } from '../../components/pasted-summaries/pasted-summaries.component';
import { AudioPurgeStripComponent } from '../../components/audio-purge-strip/audio-purge-strip.component';
import { NotesPanelComponent } from '../../components/notes-panel/notes-panel.component';
import { ExportLinkStripComponent } from '../../components/export-link-strip/export-link-strip.component';
import { SettingsComponent } from '../../components/settings/settings.component';
import { SidebarSplitterComponent } from '../../components/sidebar-splitter/sidebar-splitter.component';
import { UpdateBannerComponent } from '../../components/update-banner/update-banner.component';
import { ExportFolderGateComponent } from '../../components/export-folder-gate/export-folder-gate.component';
import { OverwriteConfirmDialogComponent } from '../../components/overwrite-confirm-dialog/overwrite-confirm-dialog.component';
import { SystemAudioBlockDialogComponent } from '../../components/system-audio-block-dialog/system-audio-block-dialog.component';
import { UpdateConsentDialogComponent } from '../../components/update-consent-dialog/update-consent-dialog.component';
import type { SpeakerRename, TranscriptSectionDelete, TranscriptSelectionSpeakerAssignment, TranscriptSegmentEdit, TranscriptSegmentGroupSpeakerReassign, TranscriptSegmentSpeakerReassign } from '../../components/transcript-view/transcript-view.component';
import type { LiveTranscriptSegmentEdit } from '../../components/live-transcript/live-transcript.component';
import { formatMmSs } from '../../utils/format-display.util';
import { createSkillEditorControls } from './meetings-shell.page.skills.support';
import { createAudioPurgeControls, createCombinedReportControls, createNotesControls, createPastedSummariesControls } from './meetings-shell.page.notes.support';
import { createNewMeetingControls } from './meetings-shell.page.new-meeting.support';
import { createImportedTranscriptControls } from './meetings-shell.page.imported.support';
import { ImportedTranscriptsComponent } from '../../components/imported-transcripts/imported-transcripts.component';
import { createTagsControls } from './meetings-shell.page.tags.support';
import { MeetingTagsComponent } from '../../components/meeting-tags/meeting-tags.component';
import { createExportLinkControls } from './meetings-shell.page.export-link.support';
import { createExportGateControls, createExportSyncControls } from './meetings-shell.page.export-sync.support';
import { buildExportFilename, CHECKING_SYSTEM_AUDIO, createLayoutControls, createSettingsControls, createSidebarNarrowControls, createSummaryInstructionControls, createUpdateHandlers, describeLatestSpeakerUndo, describeLatestTranscriptUndo, loadUpdatesOnLaunch, MeetingOpQueue, runErrorRetry, runLiveSegmentEdited, runMeetingDeleted, runMeetingMoveRequested, runSegmentEdited, runSummarize } from './meetings-shell.page.support';

/**
 * The single window: a persistent title bar (brand + always-visible record
 * control) above a two-pane Mail/Notes-style layout (sidebar + detail pane).
 * Owns every `MeetingsFacade` call; every child component below it is dumb.
 */
@Component({
  selector: 'app-meetings-shell-page',
  imports: [ImportedTranscriptsComponent, AudioPurgeStripComponent, CombinedReportComponent, TemplatePromptDialogComponent, PastedSummariesComponent, NotesPanelComponent, ExportLinkStripComponent, MeetingTagsComponent, MeetingSidebarComponent, SidebarSplitterComponent, MeetingDetailPaneComponent, RecordControlComponent, AttributionComponent, SettingsComponent, UpdateConsentDialogComponent, SystemAudioBlockDialogComponent, ExportFolderGateComponent, OverwriteConfirmDialogComponent, UpdateBannerComponent, TranslocoPipe],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: './meetings-shell.page.html',
  styleUrl: './meetings-shell.page.scss',
})
export class MeetingsShellPage implements OnInit {
  protected readonly facade = inject(MeetingsFacade);
  protected readonly systemAudioGuard = inject(SystemAudioGuardFacade);
  private readonly summaryResume = inject(SummaryResumeFacade, { optional: true });
  private readonly route = inject(ActivatedRoute);
  private readonly router = inject(Router);
  private readonly destroyRef = inject(DestroyRef);

  protected readonly showAbout = signal(false);
  /** Local, ephemeral UI-only flag — true only for the duration of the in-flight export call. */
  protected readonly exporting = signal(false);
  /** Ephemeral flag for the in-flight `diarizeMeeting` call only — distinct from `facade.importing()` (shared with import/re-transcribe) so "Detect speakers" shows its own spinner, never a borrowed one. */
  protected readonly diarizing = signal(false);

  protected readonly modelsReady = computed(() => this.facade.modelsStatus()?.allPresent === true);
  protected readonly systemAudioStatus = computed(() => this.facade.systemAudioStatus() ?? CHECKING_SYSTEM_AUDIO);
  /** Stop-phase signals; `Partial` view because shell specs stub the facade with member subsets — a missing signal degrades to `null`, never throws. */
  private readonly lifecycleSignals = this.facade as Partial<Pick<MeetingsFacade, 'stopPhase' | 'recordingHealth'>>;
  protected readonly stopPhase = computed(() => this.lifecycleSignals.stopPhase?.() ?? null);
  protected readonly recordingHealth = computed(() => this.lifecycleSignals.recordingHealth?.() ?? null);
  protected readonly updateHandlers = createUpdateHandlers(this.facade);
  /** Settings-modal surface: `showSettings()` + toggle/backdrop handlers; opens on native menu requests (see `createSettingsControls`). */
  protected readonly settings = createSettingsControls(this.facade, this.showAbout, this.destroyRef);
  protected readonly exportLink = createExportLinkControls(this.facade);
  protected readonly tagsControls = createTagsControls();
  protected readonly newMeeting = createNewMeetingControls(this.facade, this.systemAudioGuard);
  protected readonly importedTranscripts = createImportedTranscriptControls(this.facade);
  protected readonly exportGate = createExportGateControls();
  /** Stub-tolerant like the other facade reads: shell specs that stub the facade have no `overwrite`. */
  protected readonly overwritePending = computed(() => (this.facade as Partial<Pick<MeetingsFacade, 'overwrite'>>).overwrite?.pending() ?? null);
  protected readonly audioPurge = createAudioPurgeControls(this.facade);
  /** Per-request summary-instructions wiring: active-meeting drafts keyed by template + the change handler (see `createSummaryInstructionControls`). */
  protected readonly summaryInstructions = createSummaryInstructionControls(this.facade);
  protected readonly elapsedSec = signal(0);
  protected readonly elapsedLabel = computed(() => formatMmSs(this.elapsedSec()));

  /**
   * Id of the meeting currently being recorded, if any. Prefers the
   * `ACTIVE_RECORDING` slot (boot `recording_state` snapshot, ADR 0011) over
   * the selection — after a reload the restored session is authoritative even
   * while the route points elsewhere. Live-started → null slot, `busy()` fallback.
   */
  protected readonly recordingMeetingId = computed<MeetingId | undefined>(() => this.facade.activeRecording()?.meetingId ?? (this.facade.busy() ? this.facade.selectedMeeting()?.id : undefined));
  protected readonly pasted = createPastedSummariesControls(this.facade);
  protected readonly combined = createCombinedReportControls(this.facade);
  protected readonly skills = createSkillEditorControls(this.facade);
  protected readonly notes = createNotesControls(this.facade, this.elapsedSec, computed(() => this.recordingMeetingId() !== undefined && this.recordingMeetingId() === this.facade.selectedMeeting()?.id));

  /** Transcript-undo toolbar button label; `null` hides the button. */
  protected readonly transcriptUndoLabel = computed(() => describeLatestTranscriptUndo(this.facade.transcriptUndo()));
  /** Speaker-undo toolbar button label; `null` hides the button. */
  protected readonly speakerUndoLabel = computed(() => describeLatestSpeakerUndo(this.facade.speakerHistory()));

  private timerHandle: ReturnType<typeof setInterval> | undefined;
  /** Serialises meeting-mutating ops so two unlocked read-modify-writes of meeting.json never overlap — see `MeetingOpQueue`. */
  private readonly meetingOps = new MeetingOpQueue();

  constructor() {
    createExportSyncControls(this.facade);
    // Drives the live elapsed timer purely off `recordingState`, independent of
    // transcript/level events. Baseline seeds from `ACTIVE_RECORDING` (boot
    // `recording_state` snapshot, ADR 0011); a live-started recording → 0.
    effect(() => {
      const isRecording = this.facade.recordingState() === 'recording';
      if (isRecording && this.timerHandle === undefined) {
        this.elapsedSec.set(this.facade.activeRecording()?.elapsedSec ?? 0);
        this.timerHandle = setInterval(() => this.elapsedSec.update((value) => value + 1), 1000);
      } else if (!isRecording && this.timerHandle !== undefined) {
        clearInterval(this.timerHandle);
        this.timerHandle = undefined;
      }
    });

    this.destroyRef.onDestroy(() => {
      if (this.timerHandle !== undefined) {
        clearInterval(this.timerHandle);
      }
    });
  }

  ngOnInit(): void {
    // Re-attach a live recording FIRST (ADR 0011): its store writes await the
    // `recording_state` query, so they land after all synchronous boot work —
    // the resumed session always wins over the initial `clearSelection`.
    void this.facade.resumeActiveRecording();
    // A summary may still be running in the backend after a reload or crash.
    void this.summaryResume?.resume();

    void this.facade.loadMeetings();
    void this.facade.loadTemplates();
    void this.facade.checkModels();
    void this.facade.loadDevices();
    void this.facade.checkSystemAudio();
    void this.facade.loadSummaryLanguages();
    void this.facade.loadSummaryGuidelines();
    void this.facade.loadAppVersion();
    void this.facade.loadAudioSources();
    void this.facade.loadFolders();
    void loadUpdatesOnLaunch(this.facade);

    // Reactive, not a one-time `snapshot` read: `''` and `meeting/:id` share
    // this component, and Angular's default route-reuse keeps the instance
    // alive (never re-running `ngOnInit`) across param-only navigations — a
    // second sidebar selection would otherwise never re-open a meeting.
    this.route.paramMap
      .pipe(
        map((params) => params.get('id')),
        distinctUntilChanged(),
        takeUntilDestroyed(this.destroyRef),
      )
      .subscribe((id) => {
        if (id) {
          void this.facade.openMeeting(toMeetingId(id));
        } else {
          this.facade.clearSelection();
        }
      });
  }

  onGoHome(): void {
    void this.router.navigate(['/meetings']);
  }

  toggleAbout(): void {
    this.settings.closeSettings();
    this.showAbout.update((value) => !value);
  }

  onBackdropActivate(event: MouseEvent): void {
    if (event.target === event.currentTarget) this.toggleAbout();
  }

  onBackdropKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape' || (event.target === event.currentTarget && (event.key === 'Enter' || event.key === ' '))) {
      event.preventDefault();
      this.toggleAbout();
    }
  }

  onDeviceChanged(name: string): void {
    this.facade.selectDevice(name);
  }

  onSourceSelected(source: CaptureSource): void {
    this.facade.selectCaptureSource(source);
  }

  onAudioSourceSelected(id: string): void {
    this.facade.selectAudioSource(id);
  }

  onPermissionRequested(): void {
    void this.facade.requestSystemAudioPermission();
  }

  onRecord(): void {
    void this.systemAudioGuard.startGuarded(() => this.facade.startRecording('', this.facade.selectedDevice()?.name));
  }

  /** Stop; speaker detection is manual-only (ADR 0009) — use the "Detect speakers" button. */
  onStop(): void {
    void this.facade.stopRecording();
  }

  onCancel(): void {
    void this.facade.cancelRecording();
  }

  onMeetingSelected(id: MeetingId): void {
    if (this.facade.busy() || this.facade.importing()) {
      return;
    }
    void this.router.navigate(['/meetings/meeting', id]);
  }

  onMeetingRenamed(title: string): void {
    const meeting = this.facade.selectedMeeting();
    if (!meeting) {
      return;
    }
    void this.facade.renameMeeting(meeting.id, title);
  }

  onSegmentEdited(edit: TranscriptSegmentEdit): void { runSegmentEdited(this.facade, this.facade.selectedMeeting(), edit); }
  onLiveSegmentEdited(edit: LiveTranscriptSegmentEdit): void { runLiveSegmentEdited(this.facade, this.recordingMeetingId(), this.facade.selectedMeeting()?.id, edit); }

  /** Chip-menu rename; the backend rewrites EVERY occurrence of `label`, never just the clicked segment. */
  onSpeakerRenamed(rename: SpeakerRename): void {
    this.withSelectedMeetingId((id) => this.facade.renameSpeaker(id, rename.label, rename.name));
  }

  /** Chip-menu removal (already confirm-guarded in the transcript view); segments fall back to Others. */
  onSpeakerRemoved(label: string): void {
    this.withSelectedMeetingId((id) => this.facade.removeSpeaker(id, label));
  }

  onSegmentSpeakerReassigned(reassign: TranscriptSegmentSpeakerReassign): void {
    this.withSelectedMeetingId((id) => this.facade.setSegmentSpeaker(id, reassign.index, reassign.speaker));
  }

  /** A whole grouped block reassigned via one chip click — ONE compound undo step; see `SpeakerFacade.setSegmentSpeakers`. */
  onSegmentGroupSpeakerReassigned(reassign: TranscriptSegmentGroupSpeakerReassign): void {
    this.withSelectedMeetingId((id) => this.facade.setSegmentSpeakers(id, reassign.indices, reassign.speaker));
  }

  /** Selection-toolbar assignment: ALL indices in ONE batched call — one compound undo entry. */
  onSelectionSpeakerAssigned(assignment: TranscriptSelectionSpeakerAssignment): void {
    this.withSelectedMeetingId((id) => this.facade.setSegmentSpeakers(id, [...assignment.indices], assignment.speaker));
  }

  /** Chip-menu section delete (already confirm-guarded in the transcript view) — ONE compound undo step; see `TranscriptEditingFacade.deleteTranscriptSection`. */
  onSectionDeleted(event: TranscriptSectionDelete): void {
    this.withSelectedMeetingId((id) => this.facade.deleteTranscriptSection(id, event.indices));
  }

  /** Toolbar "Undo" over the transcript-undo slot (delete/merge inverses). */
  onUndoTranscriptRequested(): void {
    void this.facade.undoLastTranscriptOp();
  }

  /** Toolbar "Undo" over the speaker-undo stack. */
  onUndoSpeakerRequested(): void {
    void this.facade.undoLastSpeakerOp();
  }

  /** Runs a meeting mutation against the selected meeting's id, queued behind any in-flight op; a no-op when nothing is selected. */
  private withSelectedMeetingId(run: (id: MeetingId) => Promise<void>): void {
    this.meetingOps.enqueue(this.facade.selectedMeeting(), run);
  }

  onMeetingDeleted(id: MeetingId): void {
    runMeetingDeleted(this.facade, this.router, id);
  }

  /** Drag-and-drop and the kebab's "move to folder" both route through `facade.placeMeeting`; see `runMeetingMoveRequested`. */
  onMeetingMoveRequested(request: MeetingDragMoveRequest): void {
    runMeetingMoveRequested(this.facade, this.facade.meetings(), request);
  }

  /** Kebab-menu Archive/Unarchive — see `MeetingListItemComponent.archiveToggled`. */
  onMeetingArchiveToggled(event: { id: MeetingId; archived: boolean }): void {
    void this.facade.setMeetingArchived(event.id, event.archived);
  }

  /** Kebab-menu "move to folder" (including "No folder") — see `MeetingListItemComponent.folderChanged`. */
  onMeetingFolderChanged(event: { id: MeetingId; folderId: FolderId | null }): void {
    void this.facade.setMeetingFolder(event.id, event.folderId);
  }

  /** Retry from the hoisted error banner: re-open the selected meeting, or dismiss when none — see `runErrorRetry`. */
  onErrorRetryClicked(): void {
    runErrorRetry(this.facade);
  }

  /** "Close" on the error banner: drop the error without retrying anything. */
  onErrorDismissClicked(): void {
    this.facade.clearError();
  }

  recheckModels(): void {
    void this.facade.checkModels();
  }

  startModelDownload(): void {
    void this.facade.initializeModels();
  }

  cancelModelDownload(): void {
    void this.facade.cancelModelDownload();
  }

  summarize(templateName: string): void {
    runSummarize(this.facade, templateName);
  }

  cancelSummary(): void {
    void this.facade.cancelSummarization();
  }

  onSummaryLanguageSelected(code: string): void {
    this.facade.selectSummaryLanguage(code);
  }

  onSummaryLoadRequested(request: SummaryLoadRequest): void {
    void this.facade.loadSummary(request.meetingId, request.template, request.language);
  }

  onSummaryEdited(edit: SummaryEdit): void {
    void this.facade.editSummary(edit.meetingId, edit.template, edit.language, edit.markdown);
  }

  onSummaryDeleted(request: SummaryLoadRequest): void {
    void this.facade.deleteSummary(request.meetingId, request.template, request.language);
  }

  readonly layoutControls = createLayoutControls(this.facade);
  /** Narrow rail fallback + collapse/expand focus return — self-wiring (resize listener + effects); the template never reads it. */
  protected readonly sidebarNarrow = createSidebarNarrowControls(this.facade, this.destroyRef);
  @HostListener('window:keydown', ['$event'])
  protected onWindowKeydown(event: KeyboardEvent): void {
    this.layoutControls.onWindowKeydown(event);
  }

  exportMeeting(format: MeetingExportFormat): void {
    const meeting = this.facade.selectedMeeting();
    if (!meeting) {
      return;
    }
    this.exporting.set(true);
    void this.facade
      .exportMeeting(meeting.id, format, buildExportFilename(meeting))
      .finally(() => this.exporting.set(false));
  }

  onImportRequested(): void {
    void this.facade.importAudio();
  }

  onRetranscribeRequested(): void {
    const meeting = this.facade.selectedMeeting();
    if (!meeting) {
      return;
    }
    void this.facade.retranscribeMeeting(meeting.id, false);
  }

  onReplaceAudioRequested(): void {
    const meeting = this.facade.selectedMeeting();
    if (!meeting) {
      return;
    }
    void this.facade.retranscribeMeeting(meeting.id, true);
  }

  onCancelImportRequested(): void {
    void this.facade.cancelImport();
  }

  onDiarizeRequested(): void {
    // Re-entry guard: rapid clicks can race before the pane's disabled state
    // repaints; the "Detect speakers" button is the only trigger (ADR 0009).
    if (this.diarizing()) {
      return;
    }
    const meeting = this.facade.selectedMeeting();
    if (!meeting) {
      return;
    }
    this.diarizing.set(true);
    void this.facade.diarizeMeeting(meeting.id).finally(() => this.diarizing.set(false));
  }

  onFolderCreated(name: string): void {
    void this.facade.createFolder(name);
  }

  onSeriesCreated(event: { parentId: FolderId; name: string }): void {
    void this.facade.createFolder(event.name, event.parentId);
  }

  onFolderRenamed(event: { id: FolderId; name: string }): void {
    void this.facade.renameFolder(event.id, event.name);
  }

  onFolderDeleted(id: FolderId): void { void this.facade.deleteFolder(id); }

  onFolderToggled(id: FolderId): void {
    this.facade.toggleFolderExpanded(id);
  }
}
