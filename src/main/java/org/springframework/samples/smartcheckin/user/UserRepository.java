package org.springframework.samples.smartcheckin.user;

import java.util.List;
import java.util.Optional;
import org.springframework.lang.NonNull;
import org.springframework.data.domain.Page;
import org.springframework.data.domain.Pageable;

import jakarta.persistence.LockModeType;
import org.springframework.data.jpa.repository.Lock;
import org.springframework.data.jpa.repository.Query;
import org.springframework.data.repository.CrudRepository;
import org.springframework.data.repository.query.Param;

public interface UserRepository extends  CrudRepository<User, Integer>{
    
    @Query("SELECT u FROM User u LEFT JOIN FETCH u.authority LEFT JOIN FETCH u.company WHERE u.username = :username")
    Optional<User> findByUsername(@Param("username") String username);

    @Query("SELECT u FROM User u LEFT JOIN FETCH u.authority LEFT JOIN FETCH u.company WHERE u.email = :email")
    Optional<User> findByEmail(@Param("email") String email);

    @Query("SELECT u FROM User u LEFT JOIN FETCH u.authority LEFT JOIN FETCH u.company WHERE u.username = :username OR u.email = :email")
    Optional<User> findByUsernameOrEmail(@Param("username") String username, @Param("email") String email);

    Boolean existsByUsername(String username);

    Boolean existsByEmail(String email);

    Boolean existsByPersonalCode(String personalCode);

    @Query("SELECT u FROM User u LEFT JOIN FETCH u.authority LEFT JOIN FETCH u.company WHERE u.personalCode = :personalCode")
    Optional<User> findByPersonalCode(@Param("personalCode") String personalCode);

    @NonNull
    Optional<User> findById(@NonNull Integer id);

    @Lock(LockModeType.PESSIMISTIC_WRITE)
    @Query("SELECT u FROM User u WHERE u.id = :id")
    Optional<User> findByIdWithLock(@Param("id") Integer id);

    @Override
    @NonNull
    @Query("SELECT u FROM User u LEFT JOIN FETCH u.company LEFT JOIN FETCH u.authority")
    Iterable<User> findAll();

    @Query("SELECT u FROM User u LEFT JOIN FETCH u.company LEFT JOIN FETCH u.authority WHERE u.authority.authority = :auth")
    Iterable<User> findAllByAuthority(String auth);

    @Query("SELECT u FROM User u LEFT JOIN FETCH u.company LEFT JOIN FETCH u.authority WHERE u.isApproved = false AND u.username NOT LIKE 'GDPR_DEL_%'")
    List<User> findAllPendingUsers();

    @Query("SELECT u FROM User u LEFT JOIN FETCH u.company LEFT JOIN FETCH u.authority WHERE u.isApproved = true AND u.username NOT LIKE 'GDPR_DEL_%'")
    List<User> findAllApprovedUsers();

    @Query("SELECT u FROM User u LEFT JOIN FETCH u.company LEFT JOIN FETCH u.authority WHERE u.isApproved = true AND u.authority.authority = :auth AND u.username NOT LIKE 'GDPR_DEL_%'")
    List<User> findAllApprovedUsersByAuthority(String auth);

    @Query(value = "SELECT u FROM User u LEFT JOIN FETCH u.company LEFT JOIN FETCH u.authority " +
           "WHERE u.isApproved = true AND (u.username IS NULL OR u.username NOT LIKE 'GDPR_DEL_%') " +
           "AND (:auth IS NULL OR :auth = '' OR u.authority.authority = :auth) " +
           "AND (:query IS NULL OR :query = '' OR (" +
           "LOWER(u.username) LIKE LOWER(CONCAT('%', :query, '%')) OR " +
           "LOWER(u.firstName) LIKE LOWER(CONCAT('%', :query, '%')) OR " +
           "LOWER(u.lastName) LIKE LOWER(CONCAT('%', :query, '%')) OR " +
           "LOWER(u.personalCode) LIKE LOWER(CONCAT('%', :query, '%'))))",
           countQuery = "SELECT COUNT(u) FROM User u " +
           "WHERE u.isApproved = true AND (u.username IS NULL OR u.username NOT LIKE 'GDPR_DEL_%') " +
           "AND (:auth IS NULL OR :auth = '' OR u.authority.authority = :auth) " +
           "AND (:query IS NULL OR :query = '' OR (" +
           "LOWER(u.username) LIKE LOWER(CONCAT('%', :query, '%')) OR " +
           "LOWER(u.firstName) LIKE LOWER(CONCAT('%', :query, '%')) OR " +
           "LOWER(u.lastName) LIKE LOWER(CONCAT('%', :query, '%')) OR " +
           "LOWER(u.personalCode) LIKE LOWER(CONCAT('%', :query, '%'))))")
    Page<User> searchApprovedUsersPaged(@Param("auth") String auth, @Param("query") String query, Pageable pageable);

    @Query("SELECT u FROM User u LEFT JOIN FETCH u.company LEFT JOIN FETCH u.authority " +
           "WHERE u.isApproved = true AND (u.username IS NULL OR u.username NOT LIKE 'GDPR_DEL_%') " +
           "AND (:auth IS NULL OR :auth = '' OR u.authority.authority = :auth) " +
           "AND (:query IS NULL OR :query = '' OR (" +
           "LOWER(u.username) LIKE LOWER(CONCAT('%', :query, '%')) OR " +
           "LOWER(u.firstName) LIKE LOWER(CONCAT('%', :query, '%')) OR " +
           "LOWER(u.lastName) LIKE LOWER(CONCAT('%', :query, '%')) OR " +
           "LOWER(u.personalCode) LIKE LOWER(CONCAT('%', :query, '%'))))")
    List<User> searchApprovedUsers(@Param("auth") String auth, @Param("query") String query);

    @Query("SELECT u FROM User u LEFT JOIN FETCH u.company LEFT JOIN FETCH u.authority WHERE u.company.id = :companyId")
    List<User> findByCompanyId(Integer companyId);

    @Query("SELECT COUNT(u) FROM User u WHERE (u.authority.authority IN ('EMPLOYEE', 'USER')) AND u.isApproved = true AND (u.username IS NULL OR u.username NOT LIKE 'GDPR_DEL_%')")
    long countActiveEmployees();
}