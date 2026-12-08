package org.springframework.samples.smartcheckin.formation;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.time.LocalDateTime;
import java.time.ZoneId;
import java.time.ZoneOffset;
import java.time.format.DateTimeFormatter;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.TimeUnit;

import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.data.domain.Page;
import org.springframework.data.domain.PageRequest;
import org.springframework.http.CacheControl;
import org.springframework.http.ContentDisposition;
import org.springframework.http.HttpHeaders;
import org.springframework.http.HttpStatus;
import org.springframework.http.MediaType;
import org.springframework.http.MediaTypeFactory;
import org.springframework.http.ResponseEntity;
import org.springframework.samples.smartcheckin.user.User;
import org.springframework.web.bind.annotation.DeleteMapping;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.PathVariable;
import org.springframework.web.bind.annotation.PostMapping;
import org.springframework.web.bind.annotation.PutMapping;
import org.springframework.web.bind.annotation.RequestBody;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RequestParam;
import org.springframework.web.bind.annotation.RequestPart;
import org.springframework.web.bind.annotation.RestController;
import org.springframework.web.multipart.MultipartFile;

import io.swagger.v3.oas.annotations.security.SecurityRequirement;
import io.swagger.v3.oas.annotations.tags.Tag;
import jakarta.validation.Valid;
import org.springframework.security.access.prepost.PreAuthorize;

import org.springframework.security.core.Authentication;
import org.springframework.security.core.context.SecurityContextHolder;

import org.springframework.samples.smartcheckin.user.UserService;

@RestController
@RequestMapping("/api/v1/formations")
@Tag(name = "Formations", description = "The Formations API. Contains all the operations that can be performed on a formation.")
@SecurityRequirement(name = "bearerAuth")
public class FormationRestController {

    private static final String MESSAGE_KEY = "message";

    private final FormationService formationService;
    private final FormationCheckinFacade facade;
    private final UserService userService;

    @Autowired
    public FormationRestController(FormationService formationService, FormationCheckinFacade facade, UserService userService) {
        this.formationService = formationService;
        this.facade = facade;
        this.userService = userService;
    }

    private Formation sanitizeFormationForUser(Formation f, boolean isAdmin, User currentUser) {
        if (isAdmin) {
            return f;
        }
        boolean isClosed = Boolean.TRUE.equals(f.getIsClosed()) || FormationStatus.CLOSED.equals(f.getStatus());
        boolean hasCheckedIn = false;
        if (currentUser != null && f.getAttendances() != null) {
            hasCheckedIn = f.getAttendances().stream()
                .anyMatch(a -> a.getUser() != null && currentUser.getId().equals(a.getUser().getId()) && a.getCheckInDate() != null);
        }

        List<String> docs = (isClosed || hasCheckedIn) && f.getDocumentUrls() != null
                ? f.getDocumentUrls().stream()
                        .filter(url -> !isOfficialSheetDocument(url))
                        .toList()
                : new ArrayList<>();

        Formation copy = Formation.builder()
                .name(f.getName())
                .description(f.getDescription())
                .formationDate(f.getFormationDate())
                .trainer(f.getTrainer())
                .location(f.getLocation())
                .status(f.getStatus())
                .isClosed(f.getIsClosed())
                .documentUrls(docs)
                .build();
        copy.setId(f.getId());
        return copy;
    }

    private boolean isOfficialSheetDocument(String url) {
        if (url == null) {
            return false;
        }
        String lower = url.toLowerCase();
        return lower.contains("for_99") || lower.contains("for99") || lower.contains("for 99") || lower.contains("official_sheets");
    }

    private User getCurrentUserSafe() {
        try {
            return userService.findCurrentUser();
        } catch (Exception e) {
            return null;
        }
    }

    private boolean isStaffRole(Authentication auth) {
        return auth != null && auth.getAuthorities().stream()
                .anyMatch(a -> "ADMIN".equals(a.getAuthority()) || "HR_MANAGER".equals(a.getAuthority()));
    }

    @GetMapping
    public ResponseEntity<Object> getAllFormations(
            @RequestParam(required = false) String search,
            @RequestParam(required = false) Integer page,
            @RequestParam(required = false, defaultValue = "10") Integer size) {
        Authentication auth = SecurityContextHolder.getContext().getAuthentication();
        boolean isStaff = isStaffRole(auth);
        User currentUser = isStaff ? null : getCurrentUserSafe();

        if (page != null) {
            Page<Formation> paged = formationService.findAllVisiblePaged(isStaff, search, PageRequest.of(Math.max(0, page), Math.max(1, size)));
            if (!isStaff) {
                paged = paged.map(f -> sanitizeFormationForUser(f, false, currentUser));
            }
            return ResponseEntity.ok(paged);
        }

        List<Formation> list = formationService.findAllVisible(isStaff, search);
        if (!isStaff) {
            list = list.stream().map(f -> sanitizeFormationForUser(f, false, currentUser)).toList();
        }
        return ResponseEntity.ok(list);
    }

    @GetMapping("/{id}")
    public ResponseEntity<Formation> getFormationById(@PathVariable Integer id) {
        Authentication auth = SecurityContextHolder.getContext().getAuthentication();
        boolean isStaff = isStaffRole(auth);
        User currentUser = isStaff ? null : getCurrentUserSafe();
        return formationService.findById(id)
            .filter(f -> isStaff || !FormationStatus.DRAFT.equals(f.getStatus()))
            .map(f -> sanitizeFormationForUser(f, isStaff, currentUser))
            .map(ResponseEntity::ok)
            .orElse(ResponseEntity.notFound().build());
    }

    @PostMapping("/{id}/publish")
    @PreAuthorize("hasAnyAuthority('ADMIN', 'HR_MANAGER')")
    public ResponseEntity<Object> publishFormation(
            @PathVariable Integer id,
            @RequestBody(required = false) FormationPublishRequest request) {
        try {
            Formation published = facade.publishFormation(id, request);
            return ResponseEntity.ok(published);
        } catch (IllegalArgumentException | IllegalStateException e) {
            return ResponseEntity.badRequest().body(Map.of(MESSAGE_KEY, e.getMessage()));
        }
    }

    @PostMapping(consumes = { MediaType.MULTIPART_FORM_DATA_VALUE })
    @PreAuthorize("hasAnyAuthority('ADMIN', 'HR_MANAGER')")
    public ResponseEntity<Formation> createFormation(
            @RequestPart("formation") @Valid FormationRequest request,
            @RequestPart(value = "files", required = false) List<MultipartFile> files) {
        Formation saved = facade.createFormation(request, files);
        return ResponseEntity.ok(saved);
    }

    @PutMapping(value = "/{id}", consumes = { MediaType.MULTIPART_FORM_DATA_VALUE })
    @PreAuthorize("hasAnyAuthority('ADMIN', 'HR_MANAGER')")
    public ResponseEntity<Formation> updateFormation(
            @PathVariable Integer id,
            @RequestPart("formation") @Valid FormationRequest request,
            @RequestPart(value = "files", required = false) List<MultipartFile> files) {
        Formation saved = facade.updateFormation(id, request, files);
        return ResponseEntity.ok(saved);
    }

    @PostMapping("/{id}/attend")
    @PreAuthorize("hasAnyAuthority('ADMIN', 'HR_MANAGER')")
    public ResponseEntity<Object> registerAttendance(@PathVariable Integer id, @RequestBody(required = false) AttendRequest request) {
        try {
            String code = request != null ? request.getPersonalCode() : null;
            Boolean withinWorkingHours = request == null || !Boolean.FALSE.equals(request.getWithinWorkingHours());
            Formation formation = facade.registerAttendance(id, code, withinWorkingHours);
            return ResponseEntity.ok(formation);
        } catch (IllegalArgumentException | IllegalStateException e) {
            return ResponseEntity.badRequest().body(Map.of(MESSAGE_KEY, e.getMessage()));
        }
    }

    @PostMapping("/{id}/checkout")
    public ResponseEntity<Object> checkoutAttendance(@PathVariable Integer id, @Valid @RequestBody FormationCheckoutRequest request) {
        try {
            Formation formation = facade.checkoutAttendance(id, request.getSignature(), request.getToken());
            return ResponseEntity.ok(formation);
        } catch (IllegalArgumentException | IllegalStateException e) {
            return ResponseEntity.badRequest().body(Map.of(MESSAGE_KEY, e.getMessage()));
        }
    }

    @PostMapping("/{formationId}/attendances")
    @PreAuthorize("hasAnyAuthority('ADMIN', 'HR_MANAGER')")
    public ResponseEntity<String> addAttendee(@PathVariable Integer formationId, @RequestBody Map<String, Integer> payload) {
        try {
            Integer userId = payload.get("userId");
            facade.addAttendee(formationId, userId);
            return ResponseEntity.ok("Successfully added attendee");
        } catch (Exception e) {
            return ResponseEntity.badRequest().body("Failed to add attendee");
        }
    }

    @DeleteMapping("/{formationId}/attendances/{userId}")
    @PreAuthorize("hasAnyAuthority('ADMIN', 'HR_MANAGER')")
    public ResponseEntity<String> removeAttendee(@PathVariable Integer formationId, @PathVariable Integer userId) {
        try {
            facade.removeAttendee(formationId, userId);
            return ResponseEntity.ok("Successfully removed attendee");
        } catch (Exception e) {
            return ResponseEntity.badRequest().body("Failed to remove attendee");
        }
    }

    @PostMapping("/{formationId}/attendances/{userId}/checkin")
    @PreAuthorize("hasAnyAuthority('ADMIN', 'HR_MANAGER')")
    public ResponseEntity<Object> adminCheckinAttendee(
            @PathVariable Integer formationId,
            @PathVariable Integer userId,
            @RequestBody(required = false) AdminCheckinRequest request) {
        try {
            Boolean withinWorkingHours = request == null || !Boolean.FALSE.equals(request.getWithinWorkingHours());
            Formation formation = facade.adminCheckinAttendee(formationId, userId, withinWorkingHours);
            return ResponseEntity.ok(formation);
        } catch (IllegalArgumentException | IllegalStateException e) {
            return ResponseEntity.badRequest().body(Map.of(MESSAGE_KEY, e.getMessage()));
        }
    }

    @PostMapping("/{formationId}/attendances/{userId}/checkout")
    @PreAuthorize("hasAnyAuthority('ADMIN', 'HR_MANAGER')")
    public ResponseEntity<Object> adminCheckoutAttendee(
            @PathVariable Integer formationId,
            @PathVariable Integer userId,
            @RequestBody(required = false) AdminCheckoutRequest request) {
        try {
            String signature = request != null ? request.getSignature() : null;
            Formation formation = facade.adminCheckoutAttendee(formationId, userId, signature);
            return ResponseEntity.ok(formation);
        } catch (IllegalArgumentException | IllegalStateException e) {
            return ResponseEntity.badRequest().body(Map.of(MESSAGE_KEY, e.getMessage()));
        }
    }

    private boolean canUserAccessFormationDocuments(Formation f, boolean isStaff) {
        if (isStaff) {
            return true;
        }
        if (FormationStatus.DRAFT.equals(f.getStatus())) {
            return false;
        }
        User currentUser = userService.findCurrentUser();
        boolean isClosed = Boolean.TRUE.equals(f.getIsClosed()) || FormationStatus.CLOSED.equals(f.getStatus());
        boolean hasCheckedIn = currentUser != null && f.getAttendances() != null && f.getAttendances().stream()
            .anyMatch(a -> a.getUser() != null && currentUser.getId().equals(a.getUser().getId()) && a.getCheckInDate() != null);
        return isClosed || hasCheckedIn;
    }

    private String findMatchingDocument(Formation f, String itemId, boolean isStaff) {
        return f.getDocumentUrls().stream()
            .filter(doc -> isStaff || !isOfficialSheetDocument(doc))
            .filter(doc -> {
                String[] parts = doc.split("\\|\\|");
                return parts.length >= 3 && itemId.equals(parts[2].trim());
            })
            .findFirst()
            .orElse(null);
    }

    @GetMapping("/{id}/documents/download")
    @PreAuthorize("hasAnyAuthority('ADMIN', 'HR_MANAGER', 'EMPLOYEE')")
    public ResponseEntity<byte[]> downloadFormationDocument(@PathVariable Integer id, @RequestParam String itemId) {
        Formation f = formationService.findById(id).orElse(null);
        if (f == null || f.getDocumentUrls() == null || itemId == null || itemId.isBlank()) {
            return ResponseEntity.notFound().build();
        }

        boolean isStaff = isStaffRole(SecurityContextHolder.getContext().getAuthentication());
        if (!canUserAccessFormationDocuments(f, isStaff)) {
            return ResponseEntity.status(HttpStatus.FORBIDDEN).build();
        }

        String matchedDoc = findMatchingDocument(f, itemId, isStaff);
        if (matchedDoc == null) {
            return ResponseEntity.notFound().build();
        }

        String[] parts = matchedDoc.split("\\|\\|");
        String fileName = parts.length > 0 && !parts[0].trim().isEmpty() ? parts[0].trim() : "document";
        String safeFileName = fileName.replaceAll("[\\r\\n\"\\\\/]", "_");

        try {
            byte[] bytes = formationService.downloadDocument(itemId);
            MediaType mediaType = MediaTypeFactory.getMediaType(safeFileName).orElse(MediaType.APPLICATION_OCTET_STREAM);
            HttpHeaders headers = new HttpHeaders();
            headers.setContentType(mediaType);
            headers.setContentDisposition(ContentDisposition.inline().filename(safeFileName, StandardCharsets.UTF_8).build());
            return ResponseEntity.ok()
                .cacheControl(CacheControl.maxAge(5, TimeUnit.MINUTES).cachePrivate())
                .headers(headers)
                .body(bytes);
        } catch (IOException e) {
            return ResponseEntity.status(HttpStatus.BAD_GATEWAY).build();
        }
    }

    @PostMapping("/{id}/close")
    @PreAuthorize("hasAnyAuthority('ADMIN', 'HR_MANAGER')")
    public ResponseEntity<Object> closeFormation(@PathVariable Integer id, @RequestBody(required = false) CloseFormationRequest request) {
        try {
            Formation closed = formationService.closeFormation(
                id, 
                request != null ? request.getSignature() : null, 
                request != null ? request.getObservations() : null, 
                request != null ? request.getTrainerName() : null,
                request != null ? request.getLocation() : null
            );
            return ResponseEntity.ok(closed);
        } catch (IllegalArgumentException | IllegalStateException e) {
            return ResponseEntity.badRequest().body(Map.of(MESSAGE_KEY, e.getMessage()));
        } catch (Exception e) {
            return ResponseEntity.status(HttpStatus.INTERNAL_SERVER_ERROR)
                .body(Map.of(MESSAGE_KEY, "Error al cerrar la formación: " + e.getMessage()));
        }
    }

    @DeleteMapping("/{id}")
    @PreAuthorize("hasAnyAuthority('ADMIN', 'HR_MANAGER')")
    public ResponseEntity<Object> deleteFormation(@PathVariable Integer id) {
        try {
            facade.deleteFormation(id);
            return ResponseEntity.ok(Map.of(MESSAGE_KEY, "Formación eliminada correctamente"));
        } catch (IllegalArgumentException e) {
            return ResponseEntity.badRequest().body(Map.of(MESSAGE_KEY, e.getMessage()));
        } catch (Exception e) {
            return ResponseEntity.status(HttpStatus.INTERNAL_SERVER_ERROR)
                .body(Map.of(MESSAGE_KEY, "Error al eliminar la formación: " + e.getMessage()));
        }
    }

    @GetMapping(value = "/{id}/calendar.ics", produces = "text/calendar")
    @PreAuthorize("hasAnyAuthority('ADMIN', 'HR_MANAGER', 'EMPLOYEE')")
    public ResponseEntity<byte[]> getFormationCalendarIcs(@PathVariable Integer id) {
        Formation f = formationService.findById(id).orElse(null);
        if (f == null) {
            return ResponseEntity.notFound().build();
        }

        DateTimeFormatter iCalFormat = DateTimeFormatter.ofPattern("yyyyMMdd'T'HHmmss'Z'").withZone(ZoneOffset.UTC);
        String dtStart = f.getFormationDate() != null ? f.getFormationDate().atZone(ZoneId.systemDefault()).format(iCalFormat) : "";
        String dtEnd = f.getFormationDate() != null ? f.getFormationDate().plusHours(2).atZone(ZoneId.systemDefault()).format(iCalFormat) : dtStart;
        String now = LocalDateTime.now(ZoneId.systemDefault()).atZone(ZoneId.systemDefault()).format(iCalFormat);
        String uid = "formation-" + f.getId() + "@smartcheckin.system";

        StringBuilder ics = new StringBuilder();
        ics.append("BEGIN:VCALENDAR\r\n");
        ics.append("VERSION:2.0\r\n");
        ics.append("PRODID:-//SmartCheckin//Distribution Academy//ES\r\n");
        ics.append("CALSCALE:GREGORIAN\r\n");
        ics.append("METHOD:PUBLISH\r\n");
        ics.append("BEGIN:VEVENT\r\n");
        ics.append("UID:").append(uid).append("\r\n");
        ics.append("DTSTAMP:").append(now).append("\r\n");
        if (!dtStart.isEmpty()) ics.append("DTSTART:").append(dtStart).append("\r\n");
        if (!dtEnd.isEmpty()) ics.append("DTEND:").append(dtEnd).append("\r\n");
        ics.append("SUMMARY:").append(escapeIcs(f.getName())).append("\r\n");
        if (f.getDescription() != null) ics.append("DESCRIPTION:").append(escapeIcs(f.getDescription())).append("\r\n");
        if (f.getLocation() != null) ics.append("LOCATION:").append(escapeIcs(f.getLocation())).append("\r\n");
        ics.append("STATUS:CONFIRMED\r\n");
        ics.append("END:VEVENT\r\n");
        ics.append("END:VCALENDAR\r\n");

        byte[] bytes = ics.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8);
        org.springframework.http.HttpHeaders headers = new org.springframework.http.HttpHeaders();
        headers.setContentType(org.springframework.http.MediaType.parseMediaType("text/calendar; charset=utf-8"));
        String safeName = (f.getName() != null ? f.getName().replaceAll("[^a-zA-Z0-9.-]", "_") : "formation") + ".ics";
        headers.setContentDispositionFormData("attachment", safeName);

        return ResponseEntity.ok().headers(headers).body(bytes);
    }

    private String escapeIcs(String text) {
        if (text == null) return "";
        return text.replace("\\", "\\\\")
                   .replace(";", "\\;")
                   .replace(",", "\\,")
                   .replace("\n", "\\n")
                   .replace("\r", "");
    }
}