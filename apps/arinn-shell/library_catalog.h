/*
 * SPDX-FileCopyrightText: 2026 Arinn contributors
 *
 * SPDX-License-Identifier: GPL-3.0-or-later
 */

#pragma once
#include <QObject>
#include <QTimer>
#include <QVariantList>
#include <memory>
#include <QtGlobal>

// Reads org.arinn.Library1 for the shell. Screens only see presentation
// properties. Launch is an operation; the shell never sees a file URI.
class LibraryCatalog : public QObject {
  Q_OBJECT
  Q_PROPERTY(QString descriptionEntryId READ descriptionEntryId NOTIFY descriptionChanged)
  Q_PROPERTY(QString descriptionText READ descriptionText NOTIFY descriptionChanged)
  Q_PROPERTY(QString libraryState READ libraryState NOTIFY catalogChanged)
  Q_PROPERTY(QVariantList tabs READ tabs NOTIFY catalogChanged)
  Q_PROPERTY(QVariantList entries READ entries NOTIFY catalogChanged)
  Q_PROPERTY(QVariantList folderEntries READ folderEntries NOTIFY catalogChanged)
  Q_PROPERTY(QVariantList newEntries READ newEntries NOTIFY catalogChanged)
  Q_PROPERTY(QVariantList continueEntries READ continueEntries NOTIFY catalogChanged)
  Q_PROPERTY(QString operationState READ operationState NOTIFY operationChanged)
  Q_PROPERTY(QString launchingId READ launchingId NOTIFY operationChanged)
public:
  explicit LibraryCatalog(QObject *parent = nullptr);
  QString libraryState() const;
  QString descriptionEntryId() const { return m_descriptionEntryId; }
  QString descriptionText() const { return m_descriptionText; }
  Q_INVOKABLE void requestDescription(const QString &entryId);
  QVariantList tabs() const { return m_tabs; }
  QVariantList entries() const { return m_entries; }
  QVariantList folderEntries() const { return m_folderEntries; }
  QVariantList newEntries() const { return m_newEntries; }
  QVariantList continueEntries() const { return m_continueEntries; }
  QString operationState() const { return m_operation; }
  QString launchingId() const { return m_launchingId; }
  Q_INVOKABLE void launch(const QString &id);
  // Launch the item with this provider-local id (Continue resume, #247).
  Q_INVOKABLE void launchContent(const QString &providerId, const QString &localId);
  // The top-level entry (a film or its series) that shows this provider-local
  // item, or an empty string (Downloads Watch, #233).
  Q_INVOKABLE QString entryIdFor(const QString &providerId,
                                 const QString &localId) const;
  // Asset URL of the backdrop (fanart, else poster) of this provider-local
  // item or the nearest parent that has one, or an empty string (#365).
  Q_INVOKABLE QString artworkFor(const QString &providerId,
                                 const QString &localId) const;
  // Asset URL of the poster of the top-level entry that entryIdFor()
  // returns for this provider-local item, or an empty string (#360).
  Q_INVOKABLE QString posterFor(const QString &providerId,
                                const QString &localId) const;
  // What the player names this provider-local item: `title`, the film or
  // its series, and `episodeLine`, "S1 E4 · Episode" for an episode. Empty
  // when the item is not in the library (#756 B11).
  Q_INVOKABLE QVariantMap titleFor(const QString &providerId,
                                   const QString &localId) const;
public slots:
  void refresh();
signals:
  void catalogChanged();
  void descriptionChanged();
  void operationChanged();
  void sessionLaunched(const QString &presentationId);

private:
  struct ItemRow {
    QString id;
    QString localId;
    QString providerId;
    QString path;
    QString generation;
    quint64 revision = 0;
    bool descriptions = false;
    QString tabId;
    QString collectionLocal;
    QString parentLocal;
    QString title;
    QString kind;
    bool hasYear = false;
    int year = 0;
    bool hasSeason = false;
    quint32 season = 0;
    bool hasEpisode = false;
    quint32 episode = 0;
    qint64 durationUs = -1;
    QString poster;
    QString fanart;
    bool available = false;
    bool hasResume = false;
    qint64 resumePosition = 0;
    qint64 resumeDuration = -1;
    bool resumeCompleted = false;
    quint64 resumeObserved = 0;
    quint64 addedAtUs = 0;
    QString backend;
    bool operator==(const ItemRow &) const = default;
  };
  struct CollectionRow {
    QString id;
    QString localId;
    QString providerId;
    QString title;
    QString kind;
  };
  struct ResumeRow {
    QString localId;
    qint64 position = 0;
    qint64 duration = -1;
    bool completed = false;
    quint64 observed = 0;
  };
  struct Catalog;
  void readProviders(const std::shared_ptr<Catalog> &catalog,
                     const QString &token = {});
  void readLibrary(const std::shared_ptr<Catalog> &catalog, int index,
                   const QString &token = {});
  void readHierarchy(const std::shared_ptr<Catalog> &catalog, int index, const QString &token = {});
  void readAdditions(const std::shared_ptr<Catalog> &catalog, int index);
  void readFeatures(const std::shared_ptr<Catalog> &catalog, int index);
  void readResumes(const std::shared_ptr<Catalog> &catalog, int index,
                   const QString &token = {});
  void failProvider(const std::shared_ptr<Catalog> &catalog, int index);
  void dropResumes(const std::shared_ptr<Catalog> &catalog, int index);
  void nextProvider(const std::shared_ptr<Catalog> &catalog, int index);
  bool acceptProvider(const std::shared_ptr<Catalog> &catalog, int index);
  void applyResumes(const std::shared_ptr<Catalog> &catalog, int index);
  void finishCatalog(const std::shared_ptr<Catalog> &catalog, bool success);
  bool dropReplacedProviders(const QVariantList &providers);
  bool hasContent() const;
  void publish(bool presentationOnly = false);
  void setOperation(const QString &state);
  void watchOperation(const QString &objectPath, quint64 ticket, quint64 epoch);
  const ItemRow *findId(const QString &id) const;
  const ItemRow *seriesTarget(const ItemRow &series) const;
  const ItemRow *launchTarget(const ItemRow &row) const;
  QVariantList m_tabs;
  QVariantList m_folderEntries, m_hierarchies;
  QVariantList m_entries;
  QVariantList m_newEntries;
  QVariantList m_continueEntries;
  QList<ItemRow> m_items;
  // What the last catalogChanged announced, so that an unchanged reload
  // stays silent (#441).
  QList<ItemRow> m_publishedItems;
  QString m_publishedState;
  QList<CollectionRow> m_collections;
  // Provider ID to generation of the catalogue on screen.
  QHash<QString, QString> m_shownGenerations;
  QString m_operation;
  QString m_launchingId;
  QString m_pendingProvider, m_pendingLocal;
  bool m_connected = false, m_loaded = false, m_error = false,
       m_unreachable = false, m_refreshing = false, m_dirty = false;
  // A complete catalogue is on screen; connection flags alone do not say so.
  bool m_complete = false;
  quint64 m_epoch = 0, m_commandTicket = 0;
  QString m_descriptionEntryId, m_descriptionText, m_descriptionGeneration;
  quint64 m_descriptionRevision = 0, m_descriptionTicket = 0;
  bool m_descriptionLoaded = false, m_descriptionPending = false, m_descriptionSupported = false;
  QTimer m_timer;
};
