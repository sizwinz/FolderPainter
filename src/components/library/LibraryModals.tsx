import { useLanguage } from "../../lib/i18n";
import type { DeletionImpact, LibraryCollection } from "../../lib/types";
import { Modal } from "../Modal";

export interface DeleteIconsModalState {
  ids: string[];
  impact: DeletionImpact;
  purgeFiles: boolean;
}

interface LibraryModalsProps {
  editingCol: LibraryCollection | null;
  editColName: string;
  editColDesc: string;
  deleteColTarget: LibraryCollection | null;
  deleteModal: DeleteIconsModalState | null;
  isDeleting: boolean;
  onChangeEditColName: (value: string) => void;
  onChangeEditColDesc: (value: string) => void;
  onCloseEditCol: () => void;
  onSaveEditCol: () => void;
  onCloseDeleteCol: () => void;
  onConfirmDeleteCol: () => void;
  onCloseDeleteIcons: () => void;
  onChangePurgeFiles: (checked: boolean) => void;
  onConfirmDeleteIcons: () => void;
}

export function LibraryModals({
  editingCol,
  editColName,
  editColDesc,
  deleteColTarget,
  deleteModal,
  isDeleting,
  onChangeEditColName,
  onChangeEditColDesc,
  onCloseEditCol,
  onSaveEditCol,
  onCloseDeleteCol,
  onConfirmDeleteCol,
  onCloseDeleteIcons,
  onChangePurgeFiles,
  onConfirmDeleteIcons,
}: LibraryModalsProps) {
  const { t } = useLanguage();

  return (
    <>
      {/* Edit Collection Modal */}
      <Modal
        isOpen={Boolean(editingCol)}
        onClose={onCloseEditCol}
        labelledBy="edit-collection-modal-title"
        maxWidthClass="max-w-sm"
        panelClassName="p-4 space-y-3 text-xs"
      >
        {editingCol && (
          <>
            <h3 id="edit-collection-modal-title" className="text-sm font-semibold">
              {t("Edit Collection")}
            </h3>
            <input
              type="text"
              value={editColName}
              onChange={(e) => onChangeEditColName(e.target.value)}
              placeholder={t("Collection name")}
              className="w-full px-2.5 py-1.5 rounded-lg bg-zinc-50 dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-700"
            />
            <input
              type="text"
              value={editColDesc}
              onChange={(e) => onChangeEditColDesc(e.target.value)}
              placeholder={t("Optional description")}
              className="w-full px-2.5 py-1.5 rounded-lg bg-zinc-50 dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-700"
            />
            <div className="flex justify-end gap-2">
              <button
                type="button"
                onClick={onCloseEditCol}
                className="px-3 py-1.5 rounded-lg border border-zinc-200 dark:border-zinc-700 cursor-pointer"
              >
                {t("Cancel")}
              </button>
              <button
                type="button"
                onClick={onSaveEditCol}
                className="px-3 py-1.5 rounded-lg bg-indigo-500 text-white font-semibold cursor-pointer"
              >
                {t("Save")}
              </button>
            </div>
          </>
        )}
      </Modal>

      {/* Delete Collection Confirmation Modal */}
      <Modal
        isOpen={Boolean(deleteColTarget)}
        onClose={onCloseDeleteCol}
        labelledBy="delete-collection-modal-title"
        maxWidthClass="max-w-sm"
        panelClassName="p-4 space-y-3 text-xs"
      >
        {deleteColTarget && (
          <>
            <h3 id="delete-collection-modal-title" className="text-sm font-semibold">
              {t('Delete "{name}"?', { name: deleteColTarget.name })}
            </h3>
            <p className="text-zinc-600 dark:text-zinc-400">
              {t(
                "Deleting this collection only removes the folder grouping. All saved icons and physical .ico files remain safe in All Icons and any other collections."
              )}
            </p>
            <div className="flex justify-end gap-2">
              <button
                type="button"
                onClick={onCloseDeleteCol}
                className="px-3 py-1.5 rounded-lg border border-zinc-200 dark:border-zinc-700 cursor-pointer"
              >
                {t("Cancel")}
              </button>
              <button
                type="button"
                onClick={onConfirmDeleteCol}
                className="px-3 py-1.5 rounded-lg bg-red-500 text-white font-semibold cursor-pointer"
              >
                {t("Delete Collection")}
              </button>
            </div>
          </>
        )}
      </Modal>

      {/* Conservative Icon Deletion Warning Modal */}
      <Modal
        isOpen={Boolean(deleteModal)}
        onClose={onCloseDeleteIcons}
        canClose={!isDeleting}
        labelledBy="delete-icons-modal-title"
        maxWidthClass="max-w-md"
        panelClassName="p-4 space-y-3 text-xs"
      >
        {deleteModal && (
          <>
            <h3
              id="delete-icons-modal-title"
              className="text-sm font-semibold text-red-600 dark:text-red-400"
            >
              {deleteModal.ids.length === 1
                ? t("Remove 1 Icon from My Icons")
                : t("Remove {count} Icons from My Icons", { count: deleteModal.ids.length })}
            </h3>
            <p className="text-zinc-600 dark:text-zinc-300 leading-relaxed">
              {deleteModal.impact.warning_message}
            </p>
            <div className="rounded-lg bg-zinc-50 dark:bg-zinc-950/60 border border-zinc-200 dark:border-zinc-800 p-2.5 space-y-1 text-[11px] text-zinc-600 dark:text-zinc-400">
              <div>
                {t("Referenced in undo/redo history: {count}", {
                  count: deleteModal.impact.referenced_in_history_count,
                })}
              </div>
              <div>
                {t("Pinned to Windows context menu: {count}", {
                  count: deleteModal.impact.pinned_count,
                })}
              </div>
              <div>
                {t("Shared or legacy paths protected: {count}", {
                  count:
                    deleteModal.impact.shared_asset_count + deleteModal.impact.legacy_file_count,
                })}
              </div>
              <div>
                {t("Unreferenced library files: {count}", {
                  count: deleteModal.impact.unreferenced_managed_files.length,
                })}
              </div>
            </div>
            {deleteModal.impact.unreferenced_managed_files.length > 0 && (
              <label className="flex items-start gap-2 p-2 rounded bg-amber-50 dark:bg-amber-500/10 border border-amber-300/60 dark:border-amber-500/30 cursor-pointer text-[11px] text-amber-900 dark:text-amber-200">
                <input
                  type="checkbox"
                  checked={deleteModal.purgeFiles}
                  onChange={(e) => onChangePurgeFiles(e.target.checked)}
                  className="mt-0.5 accent-amber-600"
                />
                <span>
                  {t(
                    "Also permanently delete the {count} unreferenced .ico file(s). Leave unchecked if Windows folders copied or manually referenced these files.",
                    { count: deleteModal.impact.unreferenced_managed_files.length }
                  )}
                </span>
              </label>
            )}
            <div className="flex justify-end gap-2 pt-1">
              <button
                type="button"
                disabled={isDeleting}
                onClick={onCloseDeleteIcons}
                className="px-3 py-1.5 rounded-lg border border-zinc-200 dark:border-zinc-700 cursor-pointer"
              >
                {t("Cancel")}
              </button>
              <button
                type="button"
                disabled={isDeleting}
                onClick={onConfirmDeleteIcons}
                className="px-3 py-1.5 rounded-lg bg-red-500 hover:bg-red-600 text-white font-semibold cursor-pointer"
              >
                {isDeleting ? t("Removing...") : t("Remove Metadata")}
              </button>
            </div>
          </>
        )}
      </Modal>
    </>
  );
}
